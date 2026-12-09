//! SMTC objects and subscriptions belong to one MTA worker. Callbacks retain
//! only a wake signal; metadata never crosses a callback or survives on disk.
use crate::models::{Answer, Music};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::*,
    Win32::System::{
        SystemInformation::GetTickCount64,
        Threading::GetCurrentProcessId,
        WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    },
    core::{Error, HRESULT, Interface},
};

fn utc() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |v| v.as_millis() as i64)
}
fn tick() -> u64 {
    // SAFETY: system monotonic clock has no prerequisites.
    unsafe { GetTickCount64() }
}
// The concrete operation type is inferred from windows-rs, avoiding another
// dependency just to name IAsyncOperation. Started=0, Completed=1 in WinRT.
macro_rules! bounded {
    ($expression:expr) => {{
        let operation = $expression?;
        let deadline = Instant::now() + Duration::from_secs(2);
        while operation.Status()?.0 == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if operation.Status()?.0 != 1 {
            let _ = operation.Cancel();
            Err(Error::from_hresult(HRESULT(0x800705b4u32 as i32)))
        } else {
            operation.GetResults()
        }
    }};
}
#[derive(Default)]
struct SignalState {
    dirty: bool,
    stop: bool,
}
struct Signal {
    state: Mutex<SignalState>,
    wake: Condvar,
}
impl Signal {
    fn new() -> Self {
        Self {
            state: Mutex::new(SignalState {
                dirty: true,
                stop: false,
            }),
            wake: Condvar::new(),
        }
    }
    fn lock(&self) -> MutexGuard<'_, SignalState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn notify(&self) {
        self.lock().dirty = true;
        self.wake.notify_one();
    }
    fn stop(&self) {
        self.lock().stop = true;
        self.wake.notify_all();
    }
    fn wait(&self) -> bool {
        let state = self
            .wake
            .wait_timeout_while(self.lock(), Duration::from_secs(5), |s| !s.dirty && !s.stop)
            .unwrap_or_else(|e| e.into_inner())
            .0;
        if state.stop {
            return false;
        }
        let mut state = self
            .wake
            .wait_timeout_while(state, Duration::from_millis(250), |s| !s.stop)
            .unwrap_or_else(|e| e.into_inner())
            .0;
        if state.stop {
            return false;
        }
        state.dirty = false;
        true
    }
}
struct State {
    model: Music,
    current: Value,
    error: String,
    active: bool,
    opted: bool,
    qq: bool,
    netease: bool,
    threshold: u64,
}
impl Default for State {
    fn default() -> Self {
        Self {
            model: Music::default(),
            current: json!([]),
            error: String::new(),
            active: false,
            opted: false,
            qq: true,
            netease: true,
            threshold: 30,
        }
    }
}
struct Shared {
    state: Mutex<State>,
    generation: AtomicU32,
    signal: Arc<Signal>,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn publish(&self, epoch: u32, values: Value, now: Value, partial: bool, threshold: u64) {
        let mut state = self.lock();
        if epoch == self.generation.load(Ordering::SeqCst) && state.active {
            let _ = state.model.call(
                "observe",
                &json!({"values":values,"tick":tick(),"utc_ms":utc(),"threshold":threshold}),
            );
            state.current = now;
            state.error = if partial { "SMTC_PARTIAL" } else { "" }.into();
        }
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: created only after a successful RoInitialize on this worker.
        unsafe {
            RoUninitialize();
        }
    }
}
struct Manager {
    value: GlobalSystemMediaTransportControlsSessionManager,
    changed: Option<i64>,
}
impl Manager {
    fn new(signal: Arc<Signal>) -> windows::core::Result<Self> {
        let value = bounded!(GlobalSystemMediaTransportControlsSessionManager::RequestAsync())?;
        let mut result = Self {
            value,
            changed: None,
        };
        result.changed = Some(result.value.SessionsChanged(&TypedEventHandler::new(
            move |_, _| {
                signal.notify();
                Ok(())
            },
        ))?);
        Ok(result)
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        if let Some(token) = self.changed {
            let _ = self.value.RemoveSessionsChanged(token);
        }
    }
}
struct Session {
    value: GlobalSystemMediaTransportControlsSession,
    identity: String,
    media: Option<i64>,
    playback: Option<i64>,
    timeline: Option<i64>,
    cached: Value,
}
impl Session {
    fn new(
        value: GlobalSystemMediaTransportControlsSession,
        identity: String,
        signal: Arc<Signal>,
    ) -> windows::core::Result<Self> {
        let mut result = Self {
            value,
            identity,
            media: None,
            playback: None,
            timeline: None,
            cached: Value::Null,
        };
        let wake = signal.clone();
        result.media = Some(
            result
                .value
                .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    wake.notify();
                    Ok(())
                }))?,
        );
        let wake = signal.clone();
        result.playback = Some(result.value.PlaybackInfoChanged(&TypedEventHandler::new(
            move |_, _| {
                wake.notify();
                Ok(())
            },
        ))?);
        result.timeline = Some(
            result
                .value
                .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    signal.notify();
                    Ok(())
                }))?,
        );
        Ok(result)
    }
    fn read(&mut self, player: &str) -> windows::core::Result<Option<Value>> {
        let properties = bounded!(self.value.TryGetMediaPropertiesAsync())?;
        let info = self.value.GetPlaybackInfo()?;
        let (title, artist, album) = (
            properties.Title()?.to_string(),
            properties.Artist()?.to_string(),
            properties.AlbumTitle()?.to_string(),
        );
        if title.len() > 1024 || artist.len() > 1024 || album.len() > 1024 {
            return Ok(None);
        }
        let mut song = json!({"session":self.identity,"player":player,"title":title,"artist":artist,"album":album,"track":properties.TrackNumber()?,"position_ms":-1,"duration_ms":-1,"playing":info.PlaybackStatus()?==GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing});
        if let Ok(time) = self.value.GetTimelineProperties() {
            // A missing timeline leaves the original -1 sentinel, not a zero.
            if let (Ok(end), Ok(start), Ok(position)) =
                (time.EndTime(), time.StartTime(), time.Position())
                && end.Duration > start.Duration
            {
                song["duration_ms"] = json!(end.Duration.wrapping_sub(start.Duration) / 10000);
                song["position_ms"] = json!(position.Duration.wrapping_sub(start.Duration) / 10000);
            }
        }
        self.cached = song.clone();
        Ok(Some(song))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(token) = self.media {
            let _ = self.value.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback {
            let _ = self.value.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.timeline {
            let _ = self.value.RemoveTimelinePropertiesChanged(token);
        }
    }
}
fn sample(
    manager: &Manager,
    sessions: &mut BTreeMap<usize, Session>,
    run_id: &str,
    next: &mut u64,
    shared: &Shared,
    qq: bool,
    netease: bool,
) -> windows::core::Result<(Value, Value, bool)> {
    let mut seen = BTreeSet::new();
    let (mut observations, mut now, mut failed) = (Vec::new(), Vec::new(), false);
    for value in manager.value.GetSessions()? {
        let player = Music::default()
            .call(
                "player",
                &json!({"source":value.SourceAppUserModelId()?.to_string()}),
            )
            .unwrap_or(Value::Null);
        let player = player.as_str().unwrap_or("");
        if player.is_empty() || (player == "qq" && !qq) || (player == "netease" && !netease) {
            continue;
        }
        if seen.len() >= 16 {
            failed = true;
            break;
        }
        let id = value.as_raw() as usize;
        seen.insert(id);
        if let std::collections::btree_map::Entry::Vacant(entry) = sessions.entry(id) {
            *next = next.wrapping_add(1);
            entry.insert(Session::new(
                value,
                format!("{run_id}-{next}"),
                shared.signal.clone(),
            )?);
        }
        let entry = sessions.get_mut(&id).expect("session inserted above");
        match entry.read(player) {
            Ok(Some(song)) => {
                now.push(json!({"player":player,"title":song["title"],"artist":song["artist"],"playing":song["playing"],"position_ms":song["position_ms"],"duration_ms":song["duration_ms"]}));
                observations.push(song);
            }
            Ok(None) => {}
            Err(_) => {
                failed = true;
                if entry.cached["title"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
                {
                    let mut missing = entry.cached.clone();
                    missing["playing"] = json!(false);
                    observations.push(missing);
                }
            }
        }
    }
    sessions.retain(|id, _| seen.contains(id));
    Ok((json!(observations), json!(now), failed))
}
fn run(shared: Arc<Shared>) {
    // SAFETY: this dedicated worker initializes MTA once and uninitializes after
    // every SMTC subscription and interface has been released on the same thread.
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        shared.lock().error = "SMTC_UNAVAILABLE".into();
        return;
    }
    let _apartment = Apartment;
    let mut manager: Option<Manager> = None;
    let mut sessions = BTreeMap::new();
    // SAFETY: process ID query takes no pointers or handles.
    let run_id = format!("{}-{}", utc(), unsafe { GetCurrentProcessId() });
    let (mut next, mut last) = (0, 0);
    while shared.signal.wait() {
        let epoch = shared.generation.load(Ordering::SeqCst);
        let (enabled, opted, qq, netease, threshold) = {
            let mut state = shared.lock();
            if epoch != last {
                let _ = state.model.call("reset", &Value::Null);
                last = epoch;
            }
            (
                state.active,
                state.opted,
                state.qq,
                state.netease,
                state.threshold,
            )
        };
        // Preserve identity bindings during temporary pause/lock/suspend, without
        // querying metadata. Opting out releases all interfaces and callbacks.
        if !enabled {
            if !opted {
                sessions.clear();
                manager = None;
            }
            shared.lock().current = json!([]);
            continue;
        }
        let result = (|| -> windows::core::Result<_> {
            if manager.is_none() {
                manager = Some(Manager::new(shared.signal.clone())?);
            }
            sample(
                manager.as_ref().expect("manager initialized above"),
                &mut sessions,
                &run_id,
                &mut next,
                &shared,
                qq,
                netease,
            )
        })();
        match result {
            Ok((values, now, partial)) => {
                shared.publish(epoch, values, now, partial, threshold);
            }
            Err(_) => {
                sessions.clear();
                manager = None;
                let mut state = shared.lock();
                let _ = state.model.call("reset", &Value::Null);
                state.current = json!([]);
                state.error = "SMTC_UNAVAILABLE".into();
            }
        }
    }
    // Explicit order: subscriptions first, then manager, then MTA teardown.
    sessions.clear();
    drop(manager);
}
pub(crate) struct Capture {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}
impl Capture {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                generation: AtomicU32::new(0),
                signal: Arc::new(Signal::new()),
            }),
            worker: Mutex::new(None),
        }
    }
    fn stop(&self) {
        self.shared.signal.stop();
        if let Some(worker) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = worker.join();
        }
    }
    pub fn call(&self, op: &str, p: &Value) -> Answer {
        if op == "stop" {
            self.stop();
            return Ok(Value::Null);
        }
        if op == "configure" {
            let config = &p["config"];
            let opted = config["music_enabled"] == true;
            let active = p["monitoring"] == true && opted;
            let qq = config["music_qq"].as_bool().unwrap_or(true);
            let netease = config["music_netease"].as_bool().unwrap_or(true);
            let threshold = config["music_threshold_seconds"].as_u64().unwrap_or(30);
            let changed = {
                let mut state = self.shared.lock();
                let changed = state.active != active
                    || state.opted != opted
                    || state.qq != qq
                    || state.netease != netease
                    || state.threshold != threshold;
                state.active = active;
                state.opted = opted;
                state.qq = qq;
                state.netease = netease;
                state.threshold = threshold;
                if changed {
                    self.shared.generation.fetch_add(1, Ordering::SeqCst);
                    state.model.call("reset", &Value::Null)?;
                    state.current = json!([]);
                }
                changed
            };
            if active {
                let mut worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
                if worker.is_none() {
                    let shared = self.shared.clone();
                    *worker = Some(
                        thread::Builder::new()
                            .name("pulsetrace-music".into())
                            .spawn(move || run(shared))
                            .map_err(|_| "SMTC_UNAVAILABLE")?,
                    );
                }
            }
            if changed {
                self.shared.signal.notify();
            }
            return Ok(Value::Null);
        }
        if op == "invalidate" {
            self.shared.generation.fetch_add(1, Ordering::SeqCst);
            {
                let mut state = self.shared.lock();
                state.active = false;
                state.model.call("reset", &Value::Null)?;
                state.current = json!([]);
            }
            self.shared.signal.notify();
            return Ok(Value::Null);
        }
        let mut state = self.shared.lock();
        match op {
            "clear" => {
                self.shared.generation.fetch_add(1, Ordering::SeqCst);
                state.model.call("clear", &Value::Null)?;
                state.current = json!([]);
                Ok(Value::Null)
            }
            "rows" => state.model.call("rows", p),
            "persisted_before" => state.model.call("persisted_before", p),
            "status" => Ok(
                json!({"active":state.active,"error":state.error,"sessions":state.current,"source":"Windows SMTC"}),
            ),
            _ => Err("Unknown music monitor operation".into()),
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paused_concurrent_api_and_stale_sample_rejection() {
        fn require_sync<T: Send + Sync>() {}
        require_sync::<Capture>();
        let capture = Arc::new(Capture::new());
        capture
            .call(
                "configure",
                &json!({"config":{"music_enabled":true},"monitoring":false}),
            )
            .unwrap();
        assert!(
            capture.worker.lock().unwrap().is_none(),
            "paused opt-in does not start SMTC"
        );
        let epoch = capture.shared.generation.load(Ordering::SeqCst);
        let fixture = json!([{"title":"Synthetic track","player":"qq"}]);
        {
            let mut state = capture.shared.lock();
            state.active = true;
        }
        capture
            .shared
            .publish(epoch, json!([]), fixture.clone(), false, 30);
        assert_eq!(
            capture.call("status", &Value::Null).unwrap()["sessions"],
            fixture
        );
        capture.call("invalidate", &Value::Null).unwrap();
        // A read started before suspend/configuration cannot publish on resume.
        {
            let mut state = capture.shared.lock();
            state.active = true;
        }
        capture.shared.publish(epoch, json!([]), fixture, false, 30);
        assert!(
            capture.call("status", &Value::Null).unwrap()["sessions"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        capture.call("invalidate", &Value::Null).unwrap();
        let callers: Vec<_> = (0..4)
            .map(|role| {
                let capture = capture.clone();
                thread::spawn(move || {
                    for _ in 0..100 {
                        if role == 0 {
                            capture
                                .call("configure", &json!({"config":{},"monitoring":false}))
                                .unwrap();
                            capture.call("clear", &Value::Null).unwrap();
                            capture
                                .call("persisted_before", &json!({"minute":0}))
                                .unwrap();
                        } else {
                            assert_eq!(
                                capture.call("status", &Value::Null).unwrap()["active"],
                                false
                            );
                            assert!(
                                capture
                                    .call("rows", &Value::Null)
                                    .unwrap()
                                    .as_array()
                                    .unwrap()
                                    .is_empty()
                            );
                        }
                    }
                })
            })
            .collect();
        for caller in callers {
            caller.join().unwrap();
        }
        assert!(capture.worker.lock().unwrap().is_none());
        capture.call("stop", &Value::Null).unwrap();
        capture.call("stop", &Value::Null).unwrap();
    }
    #[test]
    fn stop_during_worker_startup_and_debounce() {
        for _ in 0..16 {
            let capture = Capture::new();
            capture
                .call(
                    "configure",
                    &json!({"config":{"music_enabled":true},"monitoring":true}),
                )
                .unwrap();
            capture.call("invalidate", &Value::Null).unwrap();
            capture.call("stop", &Value::Null).unwrap();
            assert!(capture.worker.lock().unwrap().is_none());
            assert!(
                capture.call("status", &Value::Null).unwrap()["sessions"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
        }
    }
    #[test]
    fn native_manager_subscription_lifetime() {
        // SAFETY: one matched MTA initialization on this test worker. No playback
        // controls, session enumeration, or metadata reads are performed.
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            eprintln!("SMTC manager test skipped: WinRT unavailable");
            return;
        }
        let _apartment = Apartment;
        let signal = Arc::new(Signal::new());
        match Manager::new(signal.clone()) {
            Ok(manager) => {
                drop(manager);
                assert_eq!(
                    Arc::strong_count(&signal),
                    1,
                    "event callback releases its wake signal after unsubscribe"
                );
            }
            Err(_) => eprintln!("SMTC manager test skipped: manager unavailable"),
        }
    }
}
