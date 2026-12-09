//! Foreground observations live only in this process. Only the existing minute
//! aggregates leave the monitor; no window title, document or URL is read.
use crate::{
    collector_security::Handle,
    models::{Answer, Usage},
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WAIT_TIMEOUT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW, RemoteDesktop::*, StationsAndDesktops::*,
            SystemInformation::GetTickCount64, Threading::*,
        },
        UI::{
            Accessibility::*,
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, PWSTR, w},
};

fn tick() -> u64 {
    // SAFETY: monotonic system clock has no buffer or handle prerequisites.
    unsafe { GetTickCount64() }
}
fn desktop_active() -> bool {
    let (mut session, mut size) = (0, 0);
    let mut memory = PWSTR::null();
    // SAFETY: fixed current PID/session query; Windows owns the returned buffer.
    if unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }.is_err() {
        return false;
    }
    // SAFETY: requested session is our own, with initialized pointer/size outputs.
    if unsafe {
        WTSQuerySessionInformationW(None, session, WTSSessionInfoEx, &mut memory, &mut size)
    }
    .is_err()
    {
        return false;
    }
    let active = if !memory.is_null() && size as usize >= size_of::<WTSINFOEXW>() {
        // SAFETY: successful WTS query returned this complete system-owned record.
        let info = unsafe { &*memory.0.cast::<WTSINFOEXW>() };
        // SAFETY: Level 1 selects the corresponding initialized union member.
        info.Level == 1
            && unsafe {
                info.Data.WTSInfoExLevel1.SessionState == WTSActive
                    && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_UNLOCK as i32
            }
    } else {
        false
    };
    // SAFETY: free exactly the allocation returned by successful WTS query.
    unsafe {
        WTSFreeMemory(memory.0.cast());
    }
    active
}
fn ordinary_desktop() -> bool {
    // SAFETY: query-only desktop access, with no inherited handle.
    let Ok(desktop) =
        (unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) })
    else {
        return false;
    };
    let mut name = [0u16; 64];
    let mut needed = 0;
    // SAFETY: exact initialized name buffer; desktop remains open until copying.
    let result = unsafe {
        GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of::<[u16; 64]>() as u32,
            Some(&mut needed),
        )
    };
    // SAFETY: this function exclusively owns the desktop returned above.
    unsafe {
        let _ = CloseDesktop(desktop);
    }
    let length = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    result.is_ok() && String::from_utf16_lossy(&name[..length]).eq_ignore_ascii_case("Default")
}
fn lower(mut wide: Vec<u16>) -> String {
    // SAFETY: Windows mutates only the borrowed UTF-16 buffer; no terminator needed.
    unsafe {
        CharLowerBuffW(&mut wide);
    }
    String::from_utf16_lossy(&wide)
}
#[derive(Default)]
struct Identity {
    pid: u32,
    process: Option<Handle>,
    key: String,
    name: String,
    path: String,
}
impl Identity {
    fn identify(&mut self, window: HWND) {
        let mut pid = 0;
        // SAFETY: the OS tolerates a window disappearing during this query.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
        }
        if pid != 0
            && pid == self.pid
            && self.process.as_ref().is_some_and(|p| {
                // SAFETY: cached synchronization handle stays owned while queried.
                (unsafe { WaitForSingleObject(p.0, 0) }) == WAIT_TIMEOUT
            })
        {
            return;
        }
        *self = Self::default();
        if pid == 0 {
            return;
        }
        // SAFETY: only query and synchronization access; never changes a process.
        self.process = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                pid,
            )
        }
        .ok()
        .map(Handle);
        let mut path = vec![0u16; 32768];
        let mut size = path.len() as u32;
        let (mut birth, mut exit, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let valid = self.process.as_ref().is_some_and(|p| {
            // SAFETY: four distinct outputs and a bounded live UTF-16 path buffer.
            unsafe {
                GetProcessTimes(p.0, &mut birth, &mut exit, &mut kernel, &mut user).is_ok()
                    && QueryFullProcessImageNameW(
                        p.0,
                        PROCESS_NAME_FORMAT(0),
                        PWSTR(path.as_mut_ptr()),
                        &mut size,
                    )
                    .is_ok()
            }
        });
        if !valid {
            self.key = "unknown".into();
            return;
        }
        path.truncate(size as usize);
        self.path = String::from_utf16_lossy(&path);
        let name = OsString::from_wide(&path);
        self.name = Path::new(&name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.key = lower(path);
        self.pid = pid;
    }
}
#[derive(Default)]
struct State {
    timeline: Usage,
    config: Value,
    enabled: bool,
    session: bool,
    suspended: bool,
    event_ready: bool,
    error: String,
    identity: Identity,
}
struct Shared {
    state: Mutex<State>,
    thread_id: AtomicU32,
    quitting: AtomicBool,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn sample(&self) -> Answer {
        let mut state = self.lock();
        let now = tick();
        let utc = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        let mut input = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: exact initialized LASTINPUTINFO output, with its required cbSize.
        let valid_input = unsafe { GetLastInputInfo(&mut input) }.as_bool();
        let age = u64::from((now as u32).wrapping_sub(input.dwTime));
        let last = if valid_input && age <= now {
            now - age
        } else {
            0
        };
        let mut sample = json!({"tick":now,"last_input":last,"utc_ms":utc,"identity":"","name":"","path":"","valid":false});
        if state.enabled
            && state.event_ready
            && state.session
            && !state.suspended
            && ordinary_desktop()
        {
            // SAFETY: a borrowed foreground HWND may be null; no ownership is assumed.
            let window = unsafe { GetForegroundWindow() };
            if !window.is_invalid() {
                state.identity.identify(window);
                sample["identity"] = json!(state.identity.key);
                sample["name"] = json!(state.identity.name);
                sample["path"] = json!(state.identity.path);
                let mut valid = valid_input && !state.identity.key.is_empty();
                for exclusion in state.config["usage_exclusions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    let text = lower(
                        exclusion
                            .as_str()
                            .ok_or("Invalid usage exclusion")?
                            .encode_utf16()
                            .collect(),
                    );
                    if text == state.identity.key
                        || text == state.identity.key.rsplit('\\').next().unwrap_or("")
                    {
                        valid = false;
                    }
                }
                sample["valid"] = json!(valid);
            }
        }
        let idle = state.config["usage_idle_seconds"].as_u64().unwrap_or(120);
        state
            .timeline
            .call("observe", &json!({"sample":sample,"idle_seconds":idle}))
    }
    fn observe(&self) {
        if self.sample().is_err() {
            let mut state = self.lock();
            let _ = state.timeline.call("reset", &Value::Null);
            state.error = "observation_failed".into();
        }
    }
}
thread_local! {static CURRENT:RefCell<Option<Weak<Shared>>>=const{RefCell::new(None)};}
unsafe extern "system" fn foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let shared = CURRENT.with(|c| c.borrow().as_ref().and_then(Weak::upgrade));
    if let Some(shared) = shared {
        shared.observe();
    }
}
struct WindowData {
    shared: Arc<Shared>,
    hook: Cell<HWINEVENTHOOK>,
    wts: Cell<bool>,
    check: Cell<u64>,
}
impl WindowData {
    fn maintain(&self, window: HWND) {
        let now = tick();
        if self.check.get() != 0 && now - self.check.get() < 5000 {
            return;
        }
        self.check.set(now);
        if self.hook.get().is_invalid() {
            // SAFETY: callback runs on this thread's message queue; CURRENT lives
            // until after UnhookWinEvent and the final dispatch have completed.
            self.hook.set(unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            });
        }
        if !self.wts.get() {
            // SAFETY: hidden top-level window belongs to this thread and session.
            self.wts.set(
                unsafe { WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) }.is_ok(),
            );
        }
        let active = desktop_active();
        let mut state = self.shared.lock();
        if state.session != active {
            let _ = state.timeline.call("reset", &Value::Null);
            state.session = active;
        }
        state.event_ready = !self.hook.get().is_invalid() && self.wts.get();
        if !state.event_ready {
            state.error = "session_or_foreground_notifications_unavailable".into();
        } else if state.error == "session_or_foreground_notifications_unavailable" {
            state.error.clear();
        }
    }
}
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: this class's private user-data slot contains only our borrowed
    // WindowData pointer, whose Box lives until DestroyWindow returns.
    let mut pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const WindowData;
    if message == WM_NCCREATE {
        // SAFETY: Windows supplies CREATESTRUCTW for WM_NCCREATE with our lpParam.
        pointer = unsafe { (*(lparam.0 as *const CREATESTRUCTW)).lpCreateParams.cast() };
        // SAFETY: private pointer is retained only until this window is destroyed.
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, pointer as isize);
        }
    }
    // SAFETY: nullable pointer was installed from the still-owned window Box.
    if let Some(data) = unsafe { pointer.as_ref() } {
        if message == WM_TIMER {
            data.maintain(window);
            data.shared.observe();
            return LRESULT(0);
        }
        if message == WM_WTSSESSION_CHANGE || message == WM_POWERBROADCAST {
            data.shared.observe();
            let mut state = data.shared.lock();
            let _ = state.timeline.call("reset", &Value::Null);
            if message == WM_WTSSESSION_CHANGE {
                state.session = desktop_active();
            } else if wparam.0 == PBT_APMSUSPEND as usize {
                state.suspended = true;
            } else if matches!(
                wparam.0 as u32,
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND
            ) {
                state.suspended = false;
                state.session = desktop_active();
            }
            return LRESULT(1);
        }
        if message == WM_NCDESTROY {
            // SAFETY: avoid leaving a stale context in a retiring HWND.
            unsafe {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            }
        }
    }
    // SAFETY: all unhandled messages retain standard Win32 behavior.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
fn run(shared: Arc<Shared>) {
    CURRENT.with(|c| *c.borrow_mut() = Some(Arc::downgrade(&shared)));
    let mut message = MSG::default();
    // SAFETY: create this thread's queue before publishing its message address.
    unsafe {
        let _ = PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE);
    }
    // SAFETY: current thread ID needs no handle and remains published until cleanup.
    shared
        .thread_id
        .store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
    let data = Box::new(WindowData {
        shared: shared.clone(),
        hook: Cell::new(HWINEVENTHOOK::default()),
        wts: Cell::new(false),
        check: Cell::new(0),
    });
    // SAFETY: the main module remains loaded for the lifetime of this thread.
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap_or_default();
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: HINSTANCE(module.0),
        lpszClassName: w!("PulseTrace.AppUsage"),
        ..Default::default()
    };
    // SAFETY: static class name/procedure and owned module; prior registration of
    // this exact class in the same process is reusable across monitor instances.
    unsafe {
        RegisterClassW(&class);
    }
    // SAFETY: pointer's Box stays on this worker until after final window dispatch.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            w!(""),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(class.hInstance),
            Some((&*data as *const WindowData).cast()),
        )
    }
    .ok();
    if let Some(window) = window {
        data.maintain(window);
    }
    let timer = window.map_or(0, |window| {
        // SAFETY: timer targets this live window and uses ordinary queue messages.
        unsafe { SetTimer(Some(window), 1, 1000, None) }
    });
    if window.is_none() || timer == 0 {
        shared.lock().error = "message_window_unavailable".into();
    }
    shared.observe();
    while !shared.quitting.load(Ordering::SeqCst) {
        // SAFETY: thread-local message output remains alive for dispatch.
        if unsafe { GetMessageW(&mut message, None, 0, 0) }.0 <= 0 {
            break;
        }
        // SAFETY: successful GetMessage initializes a dispatchable message.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    shared.observe();
    if !data.hook.get().is_invalid() {
        // SAFETY: hook was created on this queue and no more messages will dispatch.
        unsafe {
            let _ = UnhookWinEvent(data.hook.get());
        }
    }
    if let Some(window) = window {
        // SAFETY: unregister notifications/timer before destroying the owned window.
        unsafe {
            if data.wts.get() {
                let _ = WTSUnRegisterSessionNotification(window);
            }
            let _ = KillTimer(Some(window), 1);
            let _ = DestroyWindow(window);
        }
    }
    shared.thread_id.store(0, Ordering::SeqCst);
    CURRENT.with(|c| *c.borrow_mut() = None);
}
pub(crate) struct Capture {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}
impl Capture {
    pub fn new() -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                config: json!({}),
                ..Default::default()
            }),
            thread_id: AtomicU32::new(0),
            quitting: AtomicBool::new(false),
        });
        let context = shared.clone();
        let worker = thread::Builder::new()
            .name("pulsetrace-foreground".into())
            .spawn(move || run(context))
            .ok();
        if worker.is_none() {
            shared.lock().error = "message_window_unavailable".into();
        }
        Self { shared, worker }
    }
    fn stop(&mut self) {
        self.shared.quitting.store(true, Ordering::SeqCst);
        let id = self.shared.thread_id.load(Ordering::SeqCst);
        if id != 0 {
            // SAFETY: thread queue is created before this address is published.
            unsafe {
                let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
    pub fn call(&mut self, operation: &str, p: &Value) -> Answer {
        if operation == "stop" {
            self.stop();
            return Ok(Value::Null);
        }
        let mut state = self.shared.lock();
        match operation {
            "configure" => {
                let c = &p["config"];
                let config = json!({"usage_idle_seconds":c.get("usage_idle_seconds").cloned().unwrap_or(json!(120)),"usage_exclusions":c.get("usage_exclusions").cloned().unwrap_or(json!([]))});
                let enabled =
                    p["monitoring"] == true && c["usage_enabled"].as_bool().unwrap_or(true);
                if config != state.config || enabled != state.enabled {
                    state.timeline.call("reset", &Value::Null)?;
                    state.config = config;
                    state.enabled = enabled;
                }
                Ok(Value::Null)
            }
            "clear" | "rows" | "persisted_before" => state.timeline.call(operation, p),
            "status" => {
                let gaps = state.timeline.call("gaps", &Value::Null)?;
                Ok(
                    json!({"enabled":state.enabled,"session_active":state.session&&!state.suspended,"event_ready":state.event_ready,"error":state.error,"gaps":gaps,"sampling_ms":1000}),
                )
            }
            _ => Err("Unknown foreground capture operation".into()),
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
    fn process_handle_identity_and_window_lifetime() {
        // SAFETY: built-in hidden static window belongs to this test thread;
        // it never becomes foreground or reads another application's metadata.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let mut identity = Identity::default();
        identity.identify(window);
        // SAFETY: querying the current PID needs no process handle.
        assert_eq!(identity.pid, unsafe { GetCurrentProcessId() });
        assert!(!identity.path.is_empty());
        assert_eq!(identity.key, lower(identity.path.encode_utf16().collect()));
        let key = identity.key.clone();
        identity.identify(window);
        assert_eq!(identity.key, key);
        // SAFETY: destroy this thread's exact owned test window.
        unsafe { DestroyWindow(window) }.unwrap();
        identity.identify(HWND::default());
        assert_eq!(identity.pid, 0);
        assert!(identity.process.is_none() && identity.key.is_empty());
    }
    #[test]
    fn stop_during_startup_and_repeated_shutdown() {
        for _ in 0..16 {
            let mut capture = Capture::new();
            capture.stop();
            capture.stop();
            assert!(capture.worker.is_none());
            assert_eq!(capture.shared.thread_id.load(Ordering::SeqCst), 0);
            assert!(
                !capture.call("status", &Value::Null).unwrap()["enabled"]
                    .as_bool()
                    .unwrap()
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
}
