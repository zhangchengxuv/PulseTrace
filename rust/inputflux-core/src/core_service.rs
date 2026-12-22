//! Native Rust CoreService: owns worker and Raw Input threads, synchronization,
//! atomic capture gating, collectors, and request dispatch.
use crate::{
    campus, capture_gate, core_view,
    core_worker::{self, WorkerHost},
    icons_native,
    input_snapshot::{self, Input},
    input_state,
    models::Answer,
    mouse, music_native, ndis_native, network_model, protocol, rankings_native, raw_input_native,
    settings, usage_native,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::c_void,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::{SystemInformation::GetTickCount64, Threading::GetCurrentProcessId},
    UI::WindowsAndMessaging::{
        PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_APP, WM_CLOSE,
    },
};

pub(crate) type Reply = Box<dyn FnOnce(Value) + Send>;

fn utc_now_ms() -> i64 {
    raw_input_native::utc()
}

fn tick_count() -> u64 {
    // SAFETY: monotonic system tick counter has no prerequisites.
    unsafe { GetTickCount64() }
}

fn current_pid() -> u32 {
    // SAFETY: current process ID query has no prerequisites.
    unsafe { GetCurrentProcessId() }
}

fn merge_object(target: &mut Value, patch: &Value) {
    if let (Some(dst), Some(src)) = (target.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
}

fn post_window(window: usize, message: u32) {
    if window != 0 {
        // SAFETY: window handle belongs to this service's live Raw Input host
        // or was already destroyed, in which case PostMessageW safely fails.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(window as *mut c_void)),
                message,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

fn send_window_timeout(window: usize, message: u32, timeout_ms: u32) -> Option<usize> {
    if window == 0 {
        return None;
    }
    let mut result = 0usize;
    // SAFETY: window handle belongs to this service's Raw Input host; timeout
    // prevents deadlock if the input loop is already shutting down.
    let ok = unsafe {
        SendMessageTimeoutW(
            HWND(window as *mut c_void),
            message,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            timeout_ms,
            Some(&mut result),
        )
    };
    if ok.0 != 0 { Some(result) } else { None }
}

struct KeyboardOwner {
    generation: u32,
    state: input_state::State,
}

impl KeyboardOwner {
    fn new() -> Self {
        Self {
            generation: 0,
            state: input_state::State::new(1, 120, 0).expect("keyboard state"),
        }
    }
    fn reset_state(&mut self) {
        self.state.command(0, 0);
    }
    fn remove_device(&mut self, device: usize) {
        self.state.command(2, device as u64);
    }
    fn consume(&mut self, device: usize, scan: u16, flags: u16, vk: u16, minute: i64) {
        if let input_state::State::Keyboard(keyboard) = &mut self.state {
            keyboard.consume(device, scan, flags, vk, minute);
        }
    }
    fn replace(&mut self) {
        self.state = input_state::State::new(1, 120, 0).expect("keyboard state");
    }
}

struct State {
    session: String,
    config: Value,
    state: Value,
    campus_rules: Value,
    input_rows: Value,
    input_snapshot: input_snapshot::Snapshot,
    unsaved_batch: Value,
    unsaved_rows: Value,
    unsaved_events: Value,
    unsaved_usage: Value,
    unsaved_rankings: Value,
    flush_completed: u64,
    requests: VecDeque<(Value, Reply)>,
    input_done: bool,
    worker_done: bool,
}

struct Shared {
    data: PathBuf,
    rankings: rankings_native::Capture,
    usage: Mutex<usage_native::Capture>,
    music: music_native::Capture,
    capture_window: Arc<capture_gate::Window>,
    enabled: AtomicBool,
    stopping: AtomicBool,
    session_locked: AtomicBool,
    suspended: AtomicBool,
    quiescing: AtomicBool,
    network_rebaseline: AtomicBool,
    flush_requested: AtomicU64,
    input_window: AtomicUsize,
    reset_generation: AtomicU32,
    keyboard: Mutex<KeyboardOwner>,
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock_state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_keyboard(&self) -> MutexGuard<'_, KeyboardOwner> {
        self.keyboard.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_usage(&self) -> MutexGuard<'_, usage_native::Capture> {
        self.usage.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn capture_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
            && !self.session_locked.load(Ordering::SeqCst)
            && !self.suspended.load(Ordering::SeqCst)
            && !self.quiescing.load(Ordering::SeqCst)
    }

    fn disable_capture(&self) {
        let mut unset = 0;
        self.capture_window
            .compare(1, &mut unset, ndis_native::clock());
        self.enabled.store(false, Ordering::SeqCst);
    }

    fn on_flush_requested(&self) {
        self.flush_requested.fetch_add(1, Ordering::SeqCst);
        self.wake.notify_all();
    }

    fn on_ready(&self, window: usize) {
        self.input_window.store(window, Ordering::SeqCst);
        {
            let mut s = self.lock_state();
            s.state["input_ready"] = json!(true);
            if s.state["input_error"]
                .as_str()
                .is_some_and(|e| e.starts_with("Raw Input registration unavailable"))
            {
                s.state["input_error"] = json!("");
            }
        }
        if self.stopping.load(Ordering::SeqCst) {
            post_window(window, WM_CLOSE);
        }
    }

    fn on_session_status(&self, registered: bool, error: u32) {
        let mut s = self.lock_state();
        s.state["session_notifications_ready"] = json!(registered);
        s.state["session_notification_error_code"] = json!(error);
    }

    fn on_registration_error(&self, error: u32) {
        let mut s = self.lock_state();
        s.state["input_ready"] = json!(false);
        s.state["input_error"] =
            json!(format!("Raw Input registration unavailable; Win32={error}"));
    }

    fn on_keyboard(&self, device: usize, scan: u16, flags: u16, vk: u16, minute: i64) {
        let mut keyboard = self.lock_keyboard();
        let generation = self.reset_generation.load(Ordering::SeqCst);
        if keyboard.generation != generation {
            keyboard.reset_state();
            keyboard.generation = generation;
        }
        keyboard.consume(device, scan, flags, vk, minute);
    }

    fn on_device_removed(&self, device: usize) {
        self.lock_keyboard().remove_device(device);
    }

    fn on_input_metrics(&self, mouse: u64, keyboard: u64, errors: u64) {
        let mut s = self.lock_state();
        s.state["mouse_packets"] = json!(mouse);
        s.state["keyboard_packets"] = json!(keyboard);
        s.state["raw_read_errors"] = json!(errors);
        if errors != 0 {
            s.state["input_warning"] = json!(format!("Raw Input read errors: {errors}"));
        }
    }

    fn on_tick_mouse(&self, mouse_state: &input_state::Mouse) {
        let now = utc_now_ms();
        let minute = now / 60000;
        let from = (minute - 119).max(0);
        let to = minute + 1;
        let capacity = mouse::query_capacity(&mouse_state.minutes, mouse_state.latest, from, to);
        let mut mice = if capacity == 0 {
            Vec::new()
        } else {
            let mut out = vec![mouse::Minute::default(); capacity];
            let written = mouse::query(
                &mouse_state.minutes,
                mouse_state.latest,
                from,
                to,
                1,
                &mut out,
            );
            out.truncate(written);
            out
        };
        if mice.len() > 120 {
            mice.truncate(120);
        }
        // Lock ordering: always acquire keyboard before state to avoid inversion.
        let keyboard = self.lock_keyboard();
        let input_state::State::Keyboard(kb) = &keyboard.state else {
            return;
        };
        let active = self.capture_enabled();
        let mut s = self.lock_state();
        let result = s.input_snapshot.tick(Input {
            mice: &mice,
            keys: &kb.minutes,
            lifetime: &mouse_state.lifetime,
            diagnostics: &mouse_state.diagnostics,
            keyboard_total: kb.total,
            keyboard_capacity: kb.capacity_events,
            minute,
            now_ms: now,
            active,
        });
        s.input_rows = result["rows"].clone();
        merge_object(&mut s.state, &result["patch"]);
    }

    fn on_reset(&self) {
        self.lock_keyboard().replace();
        let mut s = self.lock_state();
        s.input_rows = json!([]);
        s.input_snapshot.pause(true);
        s.state["mouse_clicks_session"] = json!(0);
        s.state["keyboard_presses_session"] = json!(0);
    }

    fn on_session_locked(&self, locked: bool) {
        let _ = self.music.call("invalidate", &Value::Null);
        self.session_locked.store(locked, Ordering::SeqCst);
        self.lock_keyboard().reset_state();
        {
            self.lock_state().input_snapshot.pause(false);
        }
        self.on_flush_requested();
    }

    fn on_power_suspended(&self, suspended: bool) {
        let _ = self.music.call("invalidate", &Value::Null);
        if self.suspended.swap(suspended, Ordering::SeqCst) != suspended {
            self.network_rebaseline.store(true, Ordering::SeqCst);
        }
        self.lock_keyboard().reset_state();
        {
            self.lock_state().input_snapshot.pause(false);
        }
        if suspended {
            let mut unset = 0;
            self.capture_window
                .compare(1, &mut unset, ndis_native::clock());
        } else if self.enabled.load(Ordering::SeqCst) && !self.quiescing.load(Ordering::SeqCst) {
            self.capture_window.store(0, ndis_native::clock());
            self.capture_window.store(1, 0);
        }
        self.on_flush_requested();
    }

    fn status(&self) -> Answer {
        let s = self.lock_state();
        core_view::call(
            "status",
            &json!({
                "state": s.state,
                "config": s.config,
                "flags": {
                    "enabled": self.enabled.load(Ordering::SeqCst),
                    "locked": self.session_locked.load(Ordering::SeqCst),
                    "suspended": self.suspended.load(Ordering::SeqCst),
                    "quiescing": self.quiescing.load(Ordering::SeqCst),
                }
            }),
        )
    }

    fn zen_sample(&self) -> Answer {
        let base = {
            let s = self.lock_state();
            core_view::call(
                "zen_base",
                &json!({
                    "state": s.state,
                    "config": s.config,
                    "now_ms": utc_now_ms(),
                    "flags": {
                        "enabled": self.enabled.load(Ordering::SeqCst),
                        "locked": self.session_locked.load(Ordering::SeqCst),
                        "suspended": self.suspended.load(Ordering::SeqCst),
                        "quiescing": self.quiescing.load(Ordering::SeqCst),
                        "worker_done": s.worker_done,
                    }
                }),
            )?
        };
        if base["music"] == true {
            let status = self.music.call("status", &Value::Null)?;
            return core_view::call(
                "zen_track",
                &json!({"sample": base["sample"], "status": status}),
            );
        }
        Ok(base["sample"].clone())
    }

    fn campus_portal_context(&self) -> Answer {
        let s = self.lock_state();
        core_view::call(
            "portal_context",
            &json!({"config": s.config, "rules": s.campus_rules}),
        )
    }

    fn flush_now(&self, timeout: Duration) -> bool {
        let target = self.flush_requested.fetch_add(1, Ordering::SeqCst) + 1;
        self.wake.notify_all();
        let (s, _) = self
            .wake
            .wait_timeout_while(self.lock_state(), timeout, |s| {
                s.flush_completed < target && !s.worker_done
            })
            .unwrap_or_else(|e| e.into_inner());
        s.flush_completed >= target && s.state["storage_error"].as_str().unwrap_or("").is_empty()
    }

    fn retry_final_flush(&self) {
        let batch = self.lock_state().unsaved_batch.clone();
        if batch.as_object().is_none_or(|m| m.is_empty()) {
            return;
        }
        let result = core_worker::retry_final(&self.data, &batch);
        let mut s = self.lock_state();
        merge_object(&mut s.state, &result["patch"]);
        if result["cleared"] == true {
            s.unsaved_batch = json!({});
            s.unsaved_rows = json!([]);
            s.unsaved_events = json!([]);
            s.unsaved_usage = json!([]);
            s.unsaved_rankings = json!([]);
        }
    }
}

struct InputContext {
    shared: Arc<Shared>,
    mouse: *mut input_state::State,
}

unsafe extern "C" fn raw_enabled(context: *mut c_void) -> bool {
    // SAFETY: InputContext lives on the input thread stack for the entire Host::run call.
    unsafe { &*(context.cast::<InputContext>()) }
        .shared
        .capture_enabled()
}

unsafe extern "C" fn raw_keyboard(
    context: *mut c_void,
    device: usize,
    scan: u16,
    flags: u16,
    vk: u16,
    minute: i64,
) {
    // SAFETY: InputContext lives on the input thread stack for the entire Host::run call.
    unsafe { &*(context.cast::<InputContext>()) }
        .shared
        .on_keyboard(device, scan, flags, vk, minute);
}

unsafe extern "C" fn raw_notify(context: *mut c_void, event: u32, a: u64, b: u64, c: u64) {
    // SAFETY: InputContext lives on the input thread stack for the entire Host::run call.
    let ctx = unsafe { &*(context.cast::<InputContext>()) };
    match event {
        0 => ctx.shared.on_ready(a as usize),
        1 => {
            // SAFETY: raw_input_native dispatches on_tick synchronously on the
            // input thread without concurrently mutating mouse state.
            if let Some(input_state::State::Mouse(mouse)) = unsafe { ctx.mouse.as_ref() } {
                ctx.shared.on_tick_mouse(mouse);
            }
        }
        2 => ctx.shared.on_reset(),
        3 => ctx.shared.on_device_removed(a as usize),
        4 => ctx.shared.on_session_locked(a != 0),
        5 => ctx.shared.on_power_suspended(a != 0),
        6 => ctx.shared.on_registration_error(a as u32),
        7 => ctx.shared.on_session_status(a != 0, b as u32),
        8 => ctx.shared.on_flush_requested(),
        9 => ctx.shared.on_input_metrics(a, b, c),
        _ => {}
    }
}

fn run_input_thread(shared: Arc<Shared>) {
    let mut mouse = input_state::State::new(0, 1440, 0).expect("mouse state");
    let context = InputContext {
        shared: shared.clone(),
        mouse: &mut mouse,
    };
    let foreign = raw_input_native::Foreign {
        context: (&context as *const InputContext) as usize,
        enabled: raw_enabled,
        notify: raw_notify,
        keyboard: raw_keyboard,
    };
    let result =
        raw_input_native::Host::new(&mut mouse, 0, true, true, foreign).and_then(|host| host.run());
    if let Err(error) = result {
        shared.disable_capture();
        shared.lock_state().state["input_error"] = json!(error);
    }
    shared.input_window.store(0, Ordering::SeqCst);
    {
        let mut s = shared.lock_state();
        s.input_done = true;
        s.state["input_ready"] = json!(false);
    }
    shared.wake.notify_all();
}

struct WorkerAdapter {
    shared: Arc<Shared>,
    network: network_model::Network,
    ndis: crate::collector_client::Ndis,
    requests: Vec<Option<Reply>>,
    ranking_icons: BTreeMap<String, String>,
    clear_requested: bool,
}

impl WorkerAdapter {
    fn new(shared: Arc<Shared>) -> Self {
        let mut ndis = crate::collector_client::Ndis::new();
        ndis.set_window(Some(shared.capture_window.clone()));
        Self {
            shared,
            network: network_model::Network::default(),
            ndis,
            requests: Vec::new(),
            ranking_icons: BTreeMap::new(),
            clear_requested: false,
        }
    }

    fn native_context(&self, database_available: bool) -> Value {
        let mut env = {
            let s = self.shared.lock_state();
            json!({
                "config": s.config,
                "state": s.state,
                "rules": s.campus_rules,
                "input": s.input_rows,
                "unsaved_rankings": s.unsaved_rankings,
                "session": s.session,
            })
        };
        env["database_available"] = json!(database_available);
        env["directory"] = json!(self.shared.data.to_string_lossy());
        env["now_ms"] = json!(utc_now_ms());
        env["tick"] = json!(tick_count());
        env["pid"] = json!(current_pid());
        env["generation"] = json!(self.shared.reset_generation.load(Ordering::SeqCst));
        env["enabled"] = json!(self.shared.enabled.load(Ordering::SeqCst));
        env["quiescing"] = json!(self.shared.quiescing.load(Ordering::SeqCst));
        env["stopping"] = json!(self.shared.stopping.load(Ordering::SeqCst));
        env
    }

    fn native_call(&mut self, operation: &str, p: &Value) -> Answer {
        match operation {
            "rows" => match p["kind"].as_str().unwrap_or("") {
                "music" => self.shared.music.call("rows", &Value::Null),
                "usage" => self.shared.lock_usage().call("rows", &Value::Null),
                _ => self.shared.rankings.call("rows", &Value::Null),
            },
            "status" => match p["kind"].as_str().unwrap_or("") {
                "core" => self.shared.status(),
                "music" => self.shared.music.call("status", &Value::Null),
                "usage" => self.shared.lock_usage().call("status", &Value::Null),
                _ => self.shared.rankings.call("status", &Value::Null),
            },
            "rates" => self.shared.rankings.call("rates", &Value::Null),
            "flush" => {
                self.shared.on_flush_requested();
                Ok(Value::Null)
            }
            "rules" => {
                let mut s = self.shared.lock_state();
                s.campus_rules = p["rules"].clone();
                if p["clear_error"] == true {
                    s.state["campus_rule_error"] = json!("");
                }
                s.state["campus_rule_updated_ms"] = json!(utc_now_ms());
                Ok(Value::Null)
            }
            "rule_error" => {
                self.shared.lock_state().state["campus_rule_error"] = p["error"].clone();
                Ok(Value::Null)
            }
            "secret" => self.shared.rankings.call("set_secret", p),
            "clear_domains" => {
                self.shared
                    .rankings
                    .call("clear", &json!({"domains_only": true}))?;
                self.shared.lock_state().unsaved_rankings = p["retained"].clone();
                Ok(Value::Null)
            }
            "cached_icon" => {
                let key = p["cache"].as_str().unwrap_or("");
                Ok(self
                    .ranking_icons
                    .get(key)
                    .map_or(Value::Null, |icon| json!(icon)))
            }
            "icon" => {
                let icon = icons_native::application_icon(p["path"].as_str().unwrap_or(""));
                if let Some(cache) = p.get("cache").and_then(Value::as_str) {
                    if self.ranking_icons.len() >= 128 {
                        self.ranking_icons.clear();
                    }
                    self.ranking_icons.insert(cache.to_owned(), icon.clone());
                }
                Ok(json!(icon))
            }
            "monitor" => {
                let active = p["active"] == true;
                self.shared.reset_generation.fetch_add(1, Ordering::SeqCst);
                post_window(self.shared.input_window.load(Ordering::SeqCst), WM_APP + 16);
                if active {
                    self.shared.capture_window.store(0, ndis_native::clock());
                    self.shared.capture_window.store(1, 0);
                } else {
                    self.shared.capture_window.store(1, ndis_native::clock());
                }
                self.shared.enabled.store(active, Ordering::SeqCst);
                let config = self.shared.lock_state().config.clone();
                let unlocked = !self.shared.session_locked.load(Ordering::SeqCst);
                let active_unlocked = active && unlocked;
                let music_active = active_unlocked
                    && !self.shared.suspended.load(Ordering::SeqCst)
                    && !self.shared.quiescing.load(Ordering::SeqCst);
                let _ = self.shared.rankings.call(
                    "configure",
                    &json!({"config": config, "monitoring": active_unlocked}),
                );
                let _ = self.shared.lock_usage().call(
                    "configure",
                    &json!({"config": config, "monitoring": active_unlocked}),
                );
                let _ = self.shared.music.call(
                    "configure",
                    &json!({"config": config, "monitoring": music_active}),
                );
                self.shared.status()
            }
            "configure" => {
                let config = p["config"].clone();
                {
                    self.shared.lock_state().config = config.clone();
                }
                let active_unlocked = self.shared.enabled.load(Ordering::SeqCst)
                    && !self.shared.session_locked.load(Ordering::SeqCst);
                let music_active = self.shared.capture_enabled();
                let _ = self.shared.rankings.call(
                    "configure",
                    &json!({"config": config, "monitoring": active_unlocked}),
                );
                let _ = self.shared.lock_usage().call(
                    "configure",
                    &json!({"config": config, "monitoring": active_unlocked}),
                );
                let _ = self.shared.music.call(
                    "configure",
                    &json!({"config": config, "monitoring": music_active}),
                );
                Ok(Value::Null)
            }
            "reset_input" => {
                let window = self.shared.input_window.load(Ordering::SeqCst);
                if window != 0
                    && send_window_timeout(window, WM_APP + 17, 3000).is_none_or(|r| r == 0)
                {
                    return Err("Input reset did not complete; database preserved".into());
                }
                Ok(Value::Null)
            }
            "clear" => {
                let session = p["session"].as_str().ok_or("Invalid session")?.to_owned();
                {
                    let mut s = self.shared.lock_state();
                    s.session = session.clone();
                    s.state["session"] = json!(session);
                    s.unsaved_batch = json!({});
                }
                let _ = self
                    .shared
                    .rankings
                    .call("clear", &json!({"domains_only": false}));
                let _ = self.shared.lock_usage().call("clear", &Value::Null);
                let _ = self.shared.music.call("clear", &Value::Null);
                {
                    let mut s = self.shared.lock_state();
                    s.unsaved_usage = json!([]);
                    s.unsaved_rows = json!([]);
                    s.unsaved_events = json!([]);
                    s.unsaved_rankings = json!([]);
                    s.state["pending_retry_rows"] = json!(0);
                }
                self.clear_requested = true;
                Ok(Value::Null)
            }
            _ => Err("Unsupported native core operation".into()),
        }
    }
}

impl WorkerHost for WorkerAdapter {
    fn call(&mut self, operation: &str, p: &Value) -> Answer {
        match operation {
            "worker_wait" => {
                let (mut s, _) = self
                    .shared
                    .wake
                    .wait_timeout_while(self.shared.lock_state(), Duration::from_secs(1), |s| {
                        s.requests.is_empty()
                            && self.shared.flush_requested.load(Ordering::SeqCst)
                                <= s.flush_completed
                            && !(self.shared.stopping.load(Ordering::SeqCst) && s.input_done)
                    })
                    .unwrap_or_else(|e| e.into_inner());
                let mut drained = VecDeque::new();
                std::mem::swap(&mut drained, &mut s.requests);
                self.requests.clear();
                let mut requests = Vec::with_capacity(drained.len());
                for (req, reply) in drained {
                    requests.push(req);
                    self.requests.push(Some(reply));
                }
                let rows = s.input_snapshot.call("drain", &Value::Null)?;
                Ok(json!({
                    "config": s.config,
                    "session": s.session,
                    "rows": rows,
                    "done": self.shared.stopping.load(Ordering::SeqCst) && s.input_done,
                    "requested": self.shared.flush_requested.load(Ordering::SeqCst),
                    "completed": s.flush_completed,
                    "requests": requests,
                }))
            }
            "worker_configure" => {
                let collecting = self.shared.capture_enabled();
                let config = &p["config"];
                let _ = self.shared.rankings.call(
                    "configure",
                    &json!({"config": config, "monitoring": collecting}),
                );
                let _ = self.shared.lock_usage().call(
                    "configure",
                    &json!({"config": config, "monitoring": collecting}),
                );
                let _ = self.shared.music.call(
                    "configure",
                    &json!({"config": config, "monitoring": collecting}),
                );
                if p["done"] == true {
                    let _ = self.shared.rankings.call("stop", &Value::Null);
                    let _ = self.shared.lock_usage().call("stop", &Value::Null);
                    let _ = self.shared.music.call("stop", &Value::Null);
                }
                Ok(Value::Null)
            }
            "worker_network" => {
                if self.shared.network_rebaseline.swap(false, Ordering::SeqCst) {
                    let _ = self.network.call("reset", &Value::Null);
                    let _ = self.ndis.call(
                        "configure",
                        &json!({"enabled": false, "index": 0, "luid": 0, "mac": [0, 0, 0, 0, 0, 0]}),
                    );
                }
                let minute = utc_now_ms() / 60000;
                let enabled = self.shared.enabled.load(Ordering::SeqCst)
                    && !self.shared.suspended.load(Ordering::SeqCst)
                    && !self.shared.quiescing.load(Ordering::SeqCst);
                let selected = p["network_interface"].as_str().unwrap_or("");
                let mut sample = self.network.call(
                    "sample",
                    &json!({"minute": minute, "enabled": enabled, "selected": selected}),
                )?;
                self.ndis.call("configure", &sample["capture"])?;
                let snapshot = self.ndis.call("snapshot", &json!({"minute": minute}))?;
                if let (Some(dst), Some(src)) =
                    (sample["rows"].as_array_mut(), snapshot["rows"].as_array())
                {
                    dst.extend(src.iter().cloned());
                }
                sample = self.network.call(
                    "finish",
                    &json!({"sample": sample, "protocol_capture": snapshot["status"]}),
                )?;
                Ok(json!({
                    "rows": sample["rows"],
                    "events": sample["events"],
                    "status": sample["status"],
                }))
            }
            "worker_publish" => {
                let mut s = self.shared.lock_state();
                merge_object(&mut s.state, &p["patch"]);
                if let Some(unsaved) = p["unsaved"].as_object() {
                    if let Some(v) = unsaved.get("batch") {
                        s.unsaved_batch = v.clone();
                    }
                    if let Some(v) = unsaved.get("rows") {
                        s.unsaved_rows = v.clone();
                    }
                    if let Some(v) = unsaved.get("events") {
                        s.unsaved_events = v.clone();
                    }
                    if let Some(v) = unsaved.get("usage") {
                        s.unsaved_usage = v.clone();
                    }
                    if let Some(v) = unsaved.get("rankings") {
                        s.unsaved_rankings = v.clone();
                    }
                }
                Ok(Value::Null)
            }
            "worker_persisted" => {
                let floor = p["floor"].as_i64().ok_or("Invalid floor")?;
                let arg = json!({"minute": floor});
                let _ = self.shared.music.call("persisted_before", &arg);
                let _ = self.shared.lock_usage().call("persisted_before", &arg);
                let _ = self.shared.rankings.call("persisted_before", &arg);
                Ok(Value::Null)
            }
            "worker_flushed" => {
                let requested = p["requested"].as_u64().ok_or("Invalid flush count")?;
                self.shared.lock_state().flush_completed = requested;
                self.shared.wake.notify_all();
                Ok(Value::Null)
            }
            "worker_reply" => {
                let index = p["index"].as_u64().ok_or("Invalid core callback index")? as usize;
                let slot = self
                    .requests
                    .get_mut(index)
                    .ok_or("Invalid core callback index")?;
                if let Some(reply) = slot.take() {
                    reply(p["response"].clone());
                }
                Ok(Value::Null)
            }
            "worker_env" => Ok(self.native_context(p["database_available"] == true)),
            "worker_clear" => {
                let cleared = self.clear_requested;
                if self.clear_requested {
                    self.network = network_model::Network::default();
                    let mut ndis = crate::collector_client::Ndis::new();
                    ndis.set_window(Some(self.shared.capture_window.clone()));
                    self.ndis = ndis;
                    self.clear_requested = false;
                }
                Ok(json!(cleared))
            }
            "worker_done" => {
                let remaining = {
                    let mut s = self.shared.lock_state();
                    s.worker_done = true;
                    s.state["worker_stopped"] = json!(true);
                    let mut drained = VecDeque::new();
                    std::mem::swap(&mut drained, &mut s.requests);
                    drained
                };
                self.shared.wake.notify_all();
                for (req, reply) in remaining {
                    let mut response = p["response"].clone();
                    response["request_id"] = req.get("request_id").cloned().unwrap_or(Value::Null);
                    reply(response);
                }
                Ok(Value::Null)
            }
            _ => self.native_call(operation, p),
        }
    }
}

struct Threads {
    input: Option<JoinHandle<()>>,
    worker: Option<JoinHandle<()>>,
}

pub(crate) struct Service {
    shared: Arc<Shared>,
    threads: Mutex<Threads>,
}

impl Service {
    pub(crate) fn new(data: PathBuf, version: &str) -> Result<Self, String> {
        let dir = data.to_string_lossy().into_owned();
        let loaded = settings::call("load", &json!({"directory": dir}))?;
        let config = loaded["config"].clone();
        let migrate = loaded["migrate"] == true;
        let (campus_rules, campus_rule_error) =
            match campus::call("load_rules", &json!({"directory": dir})) {
                Ok(rules) => (rules, String::new()),
                Err(error) => (json!({"format": 1, "portals": []}), error),
            };
        if migrate {
            settings::call(
                "migrate",
                &json!({"directory": dir, "config": config, "now_ms": utc_now_ms()}),
            )?;
        }
        let session = format!("{}-{}", utc_now_ms(), current_pid());
        let rankings = rankings_native::Capture::new();
        rankings.call("initialize", &json!({"path": dir}))?;
        let usage = usage_native::Capture::new();
        let music = music_native::Capture::new();
        let mut state = core_view::call(
            "initial",
            &json!({"session": session, "version": version, "migrate": migrate}),
        )?;
        if !campus_rule_error.is_empty() {
            state["campus_rule_error"] = json!(campus_rule_error);
        }
        Ok(Self {
            shared: Arc::new(Shared {
                data,
                rankings,
                usage: Mutex::new(usage),
                music,
                capture_window: Arc::new(capture_gate::Window::default()),
                enabled: AtomicBool::new(false),
                stopping: AtomicBool::new(false),
                session_locked: AtomicBool::new(false),
                suspended: AtomicBool::new(false),
                quiescing: AtomicBool::new(false),
                network_rebaseline: AtomicBool::new(false),
                flush_requested: AtomicU64::new(0),
                input_window: AtomicUsize::new(0),
                reset_generation: AtomicU32::new(0),
                keyboard: Mutex::new(KeyboardOwner::new()),
                state: Mutex::new(State {
                    session,
                    config,
                    state,
                    campus_rules,
                    input_rows: json!([]),
                    input_snapshot: input_snapshot::Snapshot::default(),
                    unsaved_batch: json!({}),
                    unsaved_rows: json!([]),
                    unsaved_events: json!([]),
                    unsaved_usage: json!([]),
                    unsaved_rankings: json!([]),
                    flush_completed: 0,
                    requests: VecDeque::new(),
                    input_done: false,
                    worker_done: false,
                }),
                wake: Condvar::new(),
            }),
            threads: Mutex::new(Threads {
                input: None,
                worker: None,
            }),
        })
    }

    pub(crate) fn start(&self) -> Result<(), String> {
        let mut threads = self.threads.lock().unwrap_or_else(|e| e.into_inner());
        if threads.input.is_some() || threads.worker.is_some() {
            return Err("Core already started".into());
        }
        let capture_on_launch = self.shared.lock_state().config["capture_on_launch"] == true;
        self.shared
            .enabled
            .store(capture_on_launch, Ordering::SeqCst);
        let now = ndis_native::clock();
        self.shared.capture_window.store(0, now);
        self.shared
            .capture_window
            .store(1, if capture_on_launch { 0 } else { now });
        let worker_shared = self.shared.clone();
        let worker = thread::Builder::new()
            .name("pulsetrace-core".into())
            .spawn(move || {
                let data = worker_shared.data.clone();
                let adapter = WorkerAdapter::new(worker_shared);
                core_worker::run(data, adapter);
            })
            .map_err(|_| "Core worker thread unavailable".to_owned())?;
        let input_shared = self.shared.clone();
        let input = match thread::Builder::new()
            .name("pulsetrace-input".into())
            .spawn(move || run_input_thread(input_shared))
        {
            Ok(handle) => handle,
            Err(_) => {
                self.shared.stopping.store(true, Ordering::SeqCst);
                self.shared.disable_capture();
                self.shared.lock_state().input_done = true;
                self.shared.wake.notify_all();
                let _ = worker.join();
                return Err("Core input thread unavailable".into());
            }
        };
        threads.worker = Some(worker);
        threads.input = Some(input);
        Ok(())
    }

    pub(crate) fn stop(&self) {
        let (input, worker) = {
            let mut threads = self.threads.lock().unwrap_or_else(|e| e.into_inner());
            (threads.input.take(), threads.worker.take())
        };
        if input.is_none() && worker.is_none() {
            self.shared.retry_final_flush();
            return;
        }
        self.shared.stopping.store(true, Ordering::SeqCst);
        self.shared.disable_capture();
        post_window(self.shared.input_window.load(Ordering::SeqCst), WM_CLOSE);
        if let Some(handle) = input {
            let _ = handle.join();
        } else {
            self.shared.lock_state().input_done = true;
        }
        self.shared.wake.notify_all();
        if let Some(handle) = worker {
            let _ = handle.join();
        }
    }

    pub(crate) fn prepare_stop(&self) -> bool {
        self.shared.quiescing.store(true, Ordering::SeqCst);
        let mut unset = 0;
        self.shared
            .capture_window
            .compare(1, &mut unset, ndis_native::clock());
        let window = self.shared.input_window.load(Ordering::SeqCst);
        if window != 0 {
            let _ = send_window_timeout(window, WM_APP + 18, 1500);
        }
        let config = self.shared.lock_state().config.clone();
        let _ = self
            .shared
            .lock_usage()
            .call("configure", &json!({"config": config, "monitoring": false}));
        let _ = self
            .shared
            .music
            .call("configure", &json!({"config": config, "monitoring": false}));
        let quiesced = self
            .shared
            .rankings
            .call("quiesce", &json!({"config": config, "monitoring": false}))
            .is_ok_and(|v| v == true);
        if !quiesced {
            return false;
        }
        self.shared.flush_now(Duration::from_secs(5))
    }

    pub(crate) fn cancel_stop(&self) {
        let was_quiescing = self.shared.quiescing.swap(false, Ordering::SeqCst);
        if was_quiescing
            && self.shared.enabled.load(Ordering::SeqCst)
            && !self.shared.suspended.load(Ordering::SeqCst)
        {
            self.shared.capture_window.store(0, ndis_native::clock());
            self.shared.capture_window.store(1, 0);
        }
        self.shared.wake.notify_all();
    }

    pub(crate) fn request(&self, request: Value, reply: Reply) -> Result<(), String> {
        protocol::validate(&request)?;
        if request["type"] == "get_status" {
            let data = self.shared.status()?;
            reply(json!({
                "type": "response",
                "request_id": request["request_id"],
                "ok": true,
                "data": data,
                "error": null,
            }));
            return Ok(());
        }
        let mut s = self.shared.lock_state();
        if s.worker_done {
            return Err(format!(
                "Storage worker stopped: {}",
                s.state["storage_error"].as_str().unwrap_or("")
            ));
        }
        if s.requests.len() >= 32 {
            return Err("Request queue busy".into());
        }
        s.requests.push_back((request, reply));
        self.shared.wake.notify_one();
        Ok(())
    }

    pub(crate) fn save_campus_snapshot(&self, snapshot: Value, reply: Reply) -> Result<(), String> {
        let mut s = self.shared.lock_state();
        if s.worker_done {
            return Err(format!(
                "Storage worker stopped: {}",
                s.state["storage_error"].as_str().unwrap_or("")
            ));
        }
        if s.requests.len() >= 32 {
            return Err("Request queue busy".into());
        }
        s.requests.push_back((
            json!({"type": "save_campus_snapshot", "request_id": 0u64, "params": snapshot}),
            reply,
        ));
        self.shared.wake.notify_one();
        Ok(())
    }

    pub(crate) fn command(&self, operation: &str, p: &Value) -> Answer {
        match operation {
            "start" => {
                self.start()?;
                Ok(Value::Null)
            }
            "stop" => {
                self.stop();
                Ok(Value::Null)
            }
            "status" => self.shared.status(),
            "zen_sample" => self.shared.zen_sample(),
            "campus_portal_context" => self.shared.campus_portal_context(),
            "prepare_stop" => Ok(json!(self.prepare_stop())),
            "cancel_stop" => {
                self.cancel_stop();
                Ok(Value::Null)
            }
            "flush_now" => {
                let ms = p["timeout_ms"].as_u64().unwrap_or(5000);
                Ok(json!(self.shared.flush_now(Duration::from_millis(ms))))
            }
            _ => Err("Unknown core service operation".into()),
        }
    }

    pub(crate) fn notify(&self, event: u32, a: u64, b: u64, c: u64) {
        match event {
            0 => self.shared.on_ready(a as usize),
            2 => self.shared.on_reset(),
            3 => self.shared.on_device_removed(a as usize),
            4 => self.shared.on_session_locked(a != 0),
            5 => self.shared.on_power_suspended(a != 0),
            6 => self.shared.on_registration_error(a as u32),
            7 => self.shared.on_session_status(a != 0, b as u32),
            8 => self.shared.on_flush_requested(),
            9 => self.shared.on_input_metrics(a, b, c),
            _ => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn capture_enabled(&self) -> bool {
        self.shared.capture_enabled()
    }

    #[cfg(test)]
    pub(crate) fn on_keyboard(&self, device: usize, scan: u16, flags: u16, vk: u16, minute: i64) {
        self.shared.on_keyboard(device, scan, flags, vk, minute);
    }

    #[cfg(test)]
    pub(crate) fn on_tick(&self, mouse: &input_state::Mouse) {
        self.shared.on_tick_mouse(mouse);
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pulsetrace-core-service-{tag}-{}-{}",
            current_pid(),
            utc_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn rpc(service: &Service, request: Value) -> Value {
        let (tx, rx) = mpsc::channel();
        service
            .request(
                request,
                Box::new(move |response| {
                    let _ = tx.send(response);
                }),
            )
            .expect("request accepted");
        rx.recv_timeout(Duration::from_secs(10))
            .expect("response within timeout")
    }

    #[test]
    fn lifecycle_concurrency_and_callbacks() {
        let dir = temp_dir("lifecycle");
        let service = Arc::new(Service::new(dir.clone(), "0.9.1").expect("service created"));
        assert!(!service.capture_enabled());
        // Synchronous get_status works even before start.
        let initial = rpc(
            &service,
            json!({"type": "get_status", "request_id": 1, "params": {}}),
        );
        assert_eq!(initial["ok"], true);
        assert_eq!(initial["data"]["monitoring"], false);
        assert_eq!(initial["data"]["version"], "0.9.1");

        // Pre-start input handoff is retained across start and flushed to SQLite.
        let minute = utc_now_ms() / 60000 - 2;
        let mut mouse_state = input_state::State::new(0, 120, 0).expect("mouse state");
        if let input_state::State::Mouse(m) = &mut mouse_state {
            m.consume(&mouse::Sample {
                device: 1,
                monotonic_ms: 10,
                utc_minute: minute,
                flags: 0x0001,
                wheel_delta: 0,
                source: 0,
            });
            m.consume(&mouse::Sample {
                device: 1,
                monotonic_ms: 11,
                utc_minute: minute,
                flags: 0x0002,
                wheel_delta: 0,
                source: 0,
            });
            service.on_tick(m);
        }
        service.on_keyboard(1, 0x1E, 0, 0x41, minute);
        service.on_keyboard(1, 0x1E, 1, 0x41, minute);
        service.notify(3, 1, 0, 0);

        service.start().expect("start");
        assert_eq!(service.start().unwrap_err(), "Core already started");
        assert!(service.shared.flush_now(Duration::from_secs(10)));

        // Concurrent readers and RPC callers across 4 threads.
        let mut handles = Vec::new();
        for id in 0..4u64 {
            let svc = service.clone();
            handles.push(thread::spawn(move || {
                for step in 0..5u64 {
                    let st = svc.command("status", &Value::Null).expect("status");
                    assert_eq!(st["version"], "0.9.1");
                    let _ = svc.command("zen_sample", &Value::Null).expect("zen");
                    let _ = svc
                        .command("campus_portal_context", &Value::Null)
                        .expect("campus");
                    let resp = rpc(
                        &svc,
                        json!({"type": "ping", "request_id": id * 10 + step + 2, "params": {}}),
                    );
                    assert_eq!(resp["ok"], true);
                    assert_eq!(resp["data"]["pong"], true);
                }
            }));
        }
        for handle in handles {
            handle.join().expect("reader thread");
        }

        // Gating transitions: enable -> lock -> unlock -> suspend -> resume -> prepare/cancel.
        let enabled = rpc(
            &service,
            json!({"type": "set_monitoring", "request_id": 100, "params": {"enabled": true}}),
        );
        assert_eq!(enabled["ok"], true);
        service.notify(4, 1, 0, 0); // lock
        assert!(!service.capture_enabled());
        service.notify(4, 0, 0, 0); // unlock
        assert!(service.capture_enabled());
        service.notify(5, 1, 0, 0); // suspend
        assert!(!service.capture_enabled());
        service.notify(5, 0, 0, 0); // resume
        assert!(service.capture_enabled());
        service.notify(9, 12, 34, 0); // metrics
        service.notify(7, 1, 0, 0); // session status
        let st = service.command("status", &Value::Null).expect("status");
        assert_eq!(st["mouse_packets"], 12);
        assert_eq!(st["keyboard_packets"], 34);
        assert_eq!(st["session_notifications_ready"], true);

        assert!(service.prepare_stop());
        assert!(!service.capture_enabled());
        service.cancel_stop();
        assert!(service.capture_enabled());

        service.stop();
        service.stop(); // idempotent stop invokes retry_final_flush safely.

        // Requests after worker stop are rejected cleanly.
        let stopped_err = service
            .request(
                json!({"type": "ping", "request_id": 101, "params": {}}),
                Box::new(|_| {}),
            )
            .unwrap_err();
        assert!(stopped_err.starts_with("Storage worker stopped:"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn queued_reply_drops_cleanly_without_start() {
        let dir = temp_dir("drop");
        let dropped = Arc::new(AtomicBool::new(false));
        struct Guard(Arc<AtomicBool>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        {
            let service = Service::new(dir.clone(), "0.9.1").expect("service created");
            let guard = Guard(dropped.clone());
            service
                .request(
                    json!({"type": "ping", "request_id": 1, "params": {}}),
                    Box::new(move |_| {
                        let _keep = &guard;
                    }),
                )
                .expect("queued");
        }
        assert!(dropped.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
