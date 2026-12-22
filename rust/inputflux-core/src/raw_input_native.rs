//! Sole Raw Input registration and pump. Window callbacks borrow Rc-owned data
//! through shared references, including during destruction/reentrant dispatch.
//! Counter mutations are short and never span a foreign callback or Win32 call.
use crate::{input_state, mouse};
use std::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{
            Console::*, LibraryLoader::GetModuleHandleW, Performance::*, ProcessStatus::*,
            RemoteDesktop::*, SystemInformation::*, Threading::*,
        },
        UI::{
            Input::{KeyboardAndMouse::*, *},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, PCWSTR, PWSTR, w},
};
type ResultOf<T> = Result<T, String>;
const CLASS: PCWSTR = w!("PulseTrace.MouseProbe.RawInput");
const CALLBACK_BOUNDS: [f64; 11] = [1., 2., 5., 10., 25., 50., 100., 250., 500., 1000., 5000.];
const QUEUE_BOUNDS: [u64; 10] = [0, 1, 2, 5, 10, 25, 50, 100, 250, 1000];
static CONTROL: AtomicUsize = AtomicUsize::new(0);
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Metrics {
    pub double_click_initial_ms: u32,
    pub double_click_final_ms: u32,
    pub double_click_setting_changes: u64,
    pub mouse_packets: u64,
    pub keyboard_packets: u64,
    pub keyboard_downs: u64,
    pub read_errors: u64,
    pub message_errors: u64,
    pub callback_count: u64,
    pub callback_qpc_total: u64,
    pub callback_qpc_max: u64,
    pub callback_histogram: [u64; 12],
    pub queue_delay_histogram: [u64; 11],
    pub private_start: u64,
    pub private_end: u64,
    pub private_max: u64,
    pub working_set_max: u64,
    pub memory_samples: u64,
    pub elapsed_seconds: f64,
    pub cpu_seconds: f64,
    pub callback_max_us: f64,
    pub callback_mean_us: f64,
    pub start_utc_ms: i64,
    pub end_utc_ms: i64,
}
#[derive(Clone, Copy)]
pub(crate) struct Foreign {
    pub context: usize,
    pub enabled: unsafe extern "C" fn(*mut c_void) -> bool,
    pub notify: unsafe extern "C" fn(*mut c_void, u32, u64, u64, u64),
    pub keyboard: unsafe extern "C" fn(*mut c_void, usize, u16, u16, u16, i64),
}
struct Data {
    seconds: u32,
    keyboard_count: bool,
    callbacks: bool,
    foreign: Foreign,
    mouse: *mut input_state::State,
    metrics: UnsafeCell<Metrics>,
    frequency: i64,
    window: Cell<HWND>,
    class: Cell<u16>,
    registered: Cell<bool>,
    session_notifications: Cell<bool>,
    session_locked: Cell<bool>,
    anchor_tick: Cell<u64>,
    start_tick: Cell<u64>,
    anchor_utc: Cell<i64>,
}
fn tick() -> u64 {
    // SAFETY: monotonic system clock has no prerequisites.
    unsafe { GetTickCount64() }
}
fn filetime(value: FILETIME) -> u64 {
    ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
}
pub(crate) fn utc() -> i64 {
    // SAFETY: the system returns one FILETIME value without caller-owned buffers.
    (filetime(unsafe { GetSystemTimeAsFileTime() }) / 10000) as i64 - 11644473600000
}
fn qpc() -> i64 {
    let mut value = 0;
    // SAFETY: initialized QPC output, matching the old best-effort timing sample.
    let _ = unsafe { QueryPerformanceCounter(&mut value) };
    value
}
fn cpu() -> u64 {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: pseudo current-process handle and four initialized FILETIME outputs.
    if unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .is_err()
    {
        return 0;
    }
    filetime(kernel).wrapping_add(filetime(user))
}
fn code(error: windows::core::Error) -> u32 {
    let value = error.code().0 as u32;
    if value & 0xffff0000 == 0x80070000 {
        value & 0xffff
    } else {
        value
    }
}
fn error(operation: &str, value: u32) -> String {
    format!("{operation} failed, Win32={value}")
}
fn last_error(operation: &str) -> String {
    // SAFETY: immediate thread-local error read, before string allocation.
    error(operation, unsafe { GetLastError() }.0)
}
fn module() -> HINSTANCE {
    // SAFETY: borrowed current module, never unloaded by this host.
    HINSTANCE(unsafe { GetModuleHandleW(None) }.unwrap_or_default().0)
}
unsafe extern "system" fn console_control(event: u32) -> BOOL {
    if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT) {
        return BOOL(0);
    }
    let value = CONTROL.load(Ordering::Relaxed);
    if value == 0 {
        return BOOL(0);
    }
    // SAFETY: only a posted close to the atomically published owned pump window.
    BOOL(i32::from(
        unsafe {
            PostMessageW(
                Some(HWND(value as *mut c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        }
        .is_ok(),
    ))
}
impl Data {
    fn notify(&self, event: u32, a: u64, b: u64, c: u64) {
        if self.callbacks {
            // SAFETY: synchronous noexcept owner callback, retained through run/drop.
            unsafe { (self.foreign.notify)(self.foreign.context as *mut c_void, event, a, b, c) };
        }
    }
    fn enabled(&self) -> bool {
        if !self.callbacks {
            return true;
        }
        // SAFETY: synchronous noexcept query reads the owner's capture gate only.
        unsafe { (self.foreign.enabled)(self.foreign.context as *mut c_void) }
    }
    fn update(&self, change: impl FnOnce(&mut Metrics)) {
        // SAFETY: single input-thread owner; change is restricted to arithmetic
        // and assignment, with no external calls/reentry or escaping references.
        change(unsafe { &mut *self.metrics.get() });
    }
    fn metrics(&self) -> Metrics {
        // SAFETY: read only on the owner thread or after run/dispatch has stopped.
        unsafe { *self.metrics.get() }
    }
    fn mouse_command(&self, operation: u32, value: u64) {
        // SAFETY: retained owned mouse, no read view or other mutation is live.
        unsafe {
            if let Some(mouse) = self.mouse.as_mut() {
                mouse.command(operation, value);
            }
        }
    }
    fn mouse_consume(&self, sample: &mouse::Sample) {
        // SAFETY: same exclusive input-thread borrow, ending before callbacks.
        unsafe {
            if let Some(input_state::State::Mouse(mouse)) = self.mouse.as_mut() {
                mouse.consume(sample);
            }
        }
    }
    fn sync_clock(&self) {
        self.anchor_tick.set(tick());
        self.anchor_utc.set(utc());
    }
    fn sample_memory(&self) {
        let mut memory = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: initialized EX-sized structure, documented base-pointer cast.
        if unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            )
        }
        .is_ok()
        {
            self.update(|metrics| {
                if metrics.memory_samples == 0 {
                    metrics.private_start = memory.PrivateUsage as u64;
                }
                metrics.memory_samples = metrics.memory_samples.wrapping_add(1);
                metrics.private_end = memory.PrivateUsage as u64;
                metrics.private_max = metrics.private_max.max(memory.PrivateUsage as u64);
                metrics.working_set_max = metrics.working_set_max.max(memory.WorkingSetSize as u64);
            });
        }
    }
    fn devices(&self, remove: bool) -> [RAWINPUTDEVICE; 2] {
        let flags = if remove {
            RIDEV_REMOVE
        } else {
            RIDEV_INPUTSINK | RIDEV_DEVNOTIFY
        };
        let target = if remove {
            HWND::default()
        } else {
            self.window.get()
        };
        [
            RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 2,
                dwFlags: flags,
                hwndTarget: target,
            },
            RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 6,
                dwFlags: flags,
                hwndTarget: target,
            },
        ]
    }
    fn register(&self, remove: bool) -> windows::core::Result<()> {
        let devices = self.devices(remove);
        let count = if self.keyboard_count { 2 } else { 1 };
        // SAFETY: fixed initialized device descriptors, matching native structure.
        unsafe { RegisterRawInputDevices(&devices[..count], size_of::<RAWINPUTDEVICE>() as u32) }
    }
    fn verify_registration(&self) -> bool {
        let mut records = [RAWINPUTDEVICE::default(); 64];
        let mut count = 64;
        // SAFETY: fixed initialized descriptor capacity and count output.
        let found = unsafe {
            GetRegisteredRawInputDevices(
                Some(records.as_mut_ptr()),
                &mut count,
                size_of::<RAWINPUTDEVICE>() as u32,
            )
        };
        let (mut mouse, mut keyboard) = (false, !self.keyboard_count);
        if found != u32::MAX {
            for record in records.iter().take(found as usize) {
                if record.usUsagePage == 1
                    && record.hwndTarget == self.window.get()
                    && record.dwFlags.contains(RIDEV_INPUTSINK)
                {
                    if record.usUsage == 2 {
                        mouse = true;
                    }
                    if record.usUsage == 6 {
                        keyboard = true;
                    }
                }
            }
        }
        if (!mouse || !keyboard)
            && let Err(error) = self.register(false)
        {
            self.notify(6, code(error) as u64, 0, 0);
            return false;
        }
        self.registered.set(true);
        self.notify(0, self.window.get().0 as u64, 0, 0);
        true
    }
    fn sync_session(&self) {
        if !self.callbacks {
            return;
        }
        let mut registration_error = 0;
        if !self.session_notifications.get() {
            // SAFETY: our live hidden window, current-session notifications only.
            let registered = unsafe {
                WTSRegisterSessionNotification(self.window.get(), NOTIFY_FOR_THIS_SESSION)
            };
            match registered {
                Ok(()) => self.session_notifications.set(true),
                Err(error) => registration_error = code(error),
            }
        }
        self.notify(
            7,
            u64::from(self.session_notifications.get()),
            registration_error as u64,
            0,
        );
        let (mut memory, mut size) = (PWSTR::null(), 0);
        // SAFETY: current-server/session query writes Windows-owned memory pointer.
        if unsafe {
            WTSQuerySessionInformationW(
                None,
                WTS_CURRENT_SESSION,
                WTSSessionInfoEx,
                &mut memory,
                &mut size,
            )
        }
        .is_ok()
        {
            let mut locked = None;
            if !memory.is_null() && size as usize >= size_of::<WTSINFOEXW>() {
                // SAFETY: returned buffer is at least the documented EX structure.
                let info = unsafe { &*memory.0.cast::<WTSINFOEXW>() };
                // SAFETY: Level 1 union fields are consulted only for Level 1.
                locked = Some(
                    info.Level != 1
                        || unsafe {
                            info.Data.WTSInfoExLevel1.SessionState != WTSActive
                                || info.Data.WTSInfoExLevel1.SessionFlags
                                    != WTS_SESSIONSTATE_UNLOCK as i32
                        },
                );
            }
            // SAFETY: this allocation came from the successful WTS query above.
            unsafe { WTSFreeMemory(memory.0.cast()) };
            if let Some(locked) = locked
                && locked != self.session_locked.get()
            {
                self.session_locked.set(locked);
                self.mouse_command(0, 0);
                self.notify(4, u64::from(locked), 0, 0);
            }
        }
    }
    fn process_input(&self, input: &RAWINPUT, read: u32, now: u64, message_time: u32) {
        if read == u32::MAX
            || read < size_of::<RAWINPUTHEADER>() as u32
            || input.header.dwSize < size_of::<RAWINPUTHEADER>() as u32
            || input.header.dwSize > read
        {
            self.update(|m| m.read_errors = m.read_errors.wrapping_add(1));
            return;
        }
        let delay = (now as u32).wrapping_sub(message_time) as u64;
        let index = QUEUE_BOUNDS.partition_point(|bound| *bound < delay);
        self.update(|m| {
            m.queue_delay_histogram[index] = m.queue_delay_histogram[index].wrapping_add(1)
        });
        let event_tick = if now >= delay { now - delay } else { now };
        let event_utc = self
            .anchor_utc
            .get()
            .wrapping_add((event_tick as i64).wrapping_sub(self.anchor_tick.get() as i64));
        if input.header.dwType == RIM_TYPEMOUSE.0
            && read as usize >= offset_of!(RAWINPUT, data) + size_of::<RAWMOUSE>()
        {
            self.update(|m| m.mouse_packets = m.mouse_packets.wrapping_add(1));
            if self.enabled() {
                // SAFETY: type and complete mouse payload were checked. Read only
                // aggregate flags/delta; never copy coordinates or extra fields.
                let (flags, delta) = unsafe {
                    (
                        input.data.mouse.Anonymous.Anonymous.usButtonFlags,
                        input.data.mouse.Anonymous.Anonymous.usButtonData,
                    )
                };
                self.mouse_consume(&mouse::Sample {
                    device: input.header.hDevice.0 as usize,
                    monotonic_ms: event_tick,
                    utc_minute: event_utc / 60000,
                    flags,
                    wheel_delta: delta as i16,
                    source: if input.header.hDevice.0.is_null() {
                        1
                    } else {
                        0
                    },
                });
            }
        } else if input.header.dwType == RIM_TYPEKEYBOARD.0
            && read as usize >= offset_of!(RAWINPUT, data) + size_of::<RAWKEYBOARD>()
        {
            // SAFETY: checked complete keyboard payload; copy only scalar fields
            // already consumed by the existing count-only keyboard monitor.
            let (mut scan, mut flags, vk) = unsafe {
                (
                    input.data.keyboard.MakeCode,
                    input.data.keyboard.Flags,
                    input.data.keyboard.VKey,
                )
            };
            self.update(|m| {
                m.keyboard_packets = m.keyboard_packets.wrapping_add(1);
                if flags & RI_KEY_BREAK as u16 == 0 {
                    m.keyboard_downs = m.keyboard_downs.wrapping_add(1);
                }
            });
            if self.callbacks && self.enabled() {
                if scan == 0 {
                    // SAFETY: translation to physical scan code only, no text/input poll.
                    let mapped = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
                    scan = (mapped & 0xff) as u16;
                    if mapped & 0xff00 == 0xe000 {
                        flags |= RI_KEY_E0 as u16;
                    } else if mapped & 0xff00 == 0xe100 {
                        flags |= RI_KEY_E1 as u16;
                    }
                }
                // SAFETY: synchronous noexcept scalar callback; no raw buffer escapes.
                unsafe {
                    (self.foreign.keyboard)(
                        self.foreign.context as *mut c_void,
                        input.header.hDevice.0 as usize,
                        scan,
                        flags,
                        vk,
                        event_utc / 60000,
                    )
                };
            }
        } else {
            self.update(|m| m.read_errors = m.read_errors.wrapping_add(1));
        }
    }
    fn handle_raw(&self, lparam: LPARAM) {
        let start = qpc();
        let mut input = RAWINPUT::default();
        let mut bytes = size_of::<RAWINPUT>() as u32;
        // SAFETY: bounded initialized stack buffer, exact native header size.
        let read = unsafe {
            GetRawInputData(
                HRAWINPUT(lparam.0 as *mut c_void),
                RID_INPUT,
                Some((&mut input as *mut RAWINPUT).cast()),
                &mut bytes,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        // SAFETY: current input message time is a transient system scalar.
        self.process_input(&input, read, tick(), unsafe { GetMessageTime() } as u32);
        let pointer = (&mut input as *mut RAWINPUT).cast::<u8>();
        for index in 0..size_of::<RAWINPUT>() {
            // SAFETY: erase every byte, including padding, of our owned raw buffer.
            unsafe { ptr::write_volatile(pointer.add(index), 0) };
        }
        std::sync::atomic::compiler_fence(Ordering::SeqCst);
        let ticks = qpc().wrapping_sub(start) as u64;
        let us = ticks as f64 * 1e6 / self.frequency as f64;
        let index = CALLBACK_BOUNDS.partition_point(|bound| *bound < us);
        self.update(|m| {
            m.callback_count = m.callback_count.wrapping_add(1);
            m.callback_qpc_total = m.callback_qpc_total.wrapping_add(ticks);
            m.callback_qpc_max = m.callback_qpc_max.max(ticks);
            m.callback_histogram[index] = m.callback_histogram[index].wrapping_add(1);
        });
    }
    fn dispatch(&self, window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let value = wparam.0 as u32;
        match message {
            WM_INPUT => {
                self.handle_raw(lparam);
            }
            WM_INPUT_DEVICE_CHANGE => {
                self.mouse_command(2, lparam.0 as u64);
                self.notify(3, lparam.0 as u64, 0, 0);
                return LRESULT(0);
            }
            WM_WTSSESSION_CHANGE => {
                if self.callbacks
                    && matches!(
                        value,
                        WTS_SESSION_LOCK
                            | WTS_SESSION_UNLOCK
                            | WTS_CONSOLE_DISCONNECT
                            | WTS_REMOTE_DISCONNECT
                    )
                {
                    self.notify(1, 0, 0, 0);
                    self.mouse_command(0, 0);
                    self.sync_clock();
                    let locked = value != WTS_SESSION_UNLOCK;
                    self.session_locked.set(locked);
                    self.notify(4, u64::from(locked), 0, 0);
                    if !locked {
                        self.verify_registration();
                    }
                } else if matches!(value, WTS_REMOTE_CONNECT | WTS_CONSOLE_CONNECT) {
                    self.sync_session();
                }
                return LRESULT(0);
            }
            WM_SETTINGCHANGE => {
                // SAFETY: read-only system double-click setting, never changed here.
                let timeout = unsafe { GetDoubleClickTime() };
                let current = self.metrics().double_click_final_ms;
                if timeout != current {
                    self.update(|m| {
                        m.double_click_setting_changes =
                            m.double_click_setting_changes.wrapping_add(1);
                        m.double_click_final_ms = timeout;
                    });
                    self.mouse_command(1, timeout as u64);
                }
            }
            WM_TIMECHANGE => {
                self.sync_clock();
                self.mouse_command(0, 0);
            }
            WM_POWERBROADCAST => {
                if self.callbacks
                    && matches!(
                        value,
                        PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND
                    )
                {
                    self.notify(1, 0, 0, 0);
                    self.notify(5, u64::from(value == PBT_APMSUSPEND), 0, 0);
                    if value != PBT_APMSUSPEND {
                        self.verify_registration();
                    }
                }
                self.sync_clock();
                self.mouse_command(0, 0);
                return LRESULT(1);
            }
            WM_QUERYENDSESSION => {
                self.notify(1, 0, 0, 0);
                self.notify(8, 0, 0, 0);
                return LRESULT(1);
            }
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    self.notify(1, 0, 0, 0);
                    self.notify(5, 1, 0, 0);
                }
                return LRESULT(0);
            }
            message if message == WM_APP + 18 => {
                self.notify(1, 0, 0, 0);
                self.notify(8, 0, 0, 0);
                return LRESULT(1);
            }
            WM_TIMER => return LRESULT(0),
            message if message == WM_APP + 16 => {
                self.mouse_command(0, 0);
                return LRESULT(0);
            }
            message if message == WM_APP + 17 => {
                // SAFETY: current read-only double-click setting for fresh pairing.
                self.mouse_command(3, unsafe { GetDoubleClickTime() } as u64);
                self.notify(2, 0, 0, 0);
                return LRESULT(1);
            }
            WM_CLOSE => {
                // SAFETY: post quit to this input owner queue; RAII removes devices.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            _ => {}
        }
        // SAFETY: forward unhandled/foreground Raw Input cleanup exactly once.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
    fn close(&self) {
        CONTROL.store(0, Ordering::Relaxed);
        // SAFETY: remove only our fixed handler, even if it was never registered.
        let _ = unsafe { SetConsoleCtrlHandler(Some(console_control), false) };
        if self.registered.get() {
            let _ = self.register(true);
        }
        let window = self.window.replace(HWND::default());
        if !window.0.is_null() {
            // SAFETY: called on the same input thread as creation; callbacks
            // continue to borrow this Rc-owned Data until destruction completes.
            unsafe {
                let _ = WTSUnRegisterSessionNotification(window);
                let _ = KillTimer(Some(window), 1);
                let _ = DestroyWindow(window);
            }
        }
        if self.class.replace(0) != 0 {
            // SAFETY: owned class is released only after its sole window is gone.
            let _ = unsafe { UnregisterClassW(CLASS, Some(module())) };
        }
    }
}
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: userdata is initialized at NCCREATE and retained until DestroyWindow.
    let mut pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Data;
    if message == WM_NCCREATE {
        // SAFETY: Windows supplies CREATESTRUCTW for NCCREATE, with our Rc pointer.
        pointer = unsafe {
            (*(lparam.0 as *const CREATESTRUCTW))
                .lpCreateParams
                .cast::<Data>()
        };
        // SAFETY: store the retained shared data pointer, never an exclusive borrow.
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, pointer as isize) };
    }
    if pointer.is_null() {
        // SAFETY: normal default processing before userdata is installed.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    } else {
        // SAFETY: live shared Rc data; mutations use scoped interior fields only.
        unsafe { &*pointer }.dispatch(window, message, wparam, lparam)
    }
}
pub(crate) struct Host {
    data: Rc<Data>,
}
impl Host {
    pub(crate) fn new(
        mouse: *mut input_state::State,
        seconds: u32,
        keyboard_count: bool,
        callbacks: bool,
        foreign: Foreign,
    ) -> ResultOf<Self> {
        if (seconds == 0 && !callbacks) || seconds > 604800 {
            return Err("seconds must be 1..604800".into());
        }
        let mut frequency = 0;
        // SAFETY: initialized output for the process-independent QPC frequency.
        unsafe { QueryPerformanceFrequency(&mut frequency) }
            .map_err(|e| error("QueryPerformanceFrequency", code(e)))?;
        // SAFETY: read-only system setting; no window/input registration occurs yet.
        let timeout = unsafe { GetDoubleClickTime() };
        let data = Rc::new(Data {
            seconds,
            keyboard_count,
            callbacks,
            foreign,
            mouse,
            metrics: UnsafeCell::new(Metrics {
                double_click_initial_ms: timeout,
                double_click_final_ms: timeout,
                ..Default::default()
            }),
            frequency,
            window: Cell::new(HWND::default()),
            class: Cell::new(0),
            registered: Cell::new(false),
            session_notifications: Cell::new(false),
            session_locked: Cell::new(false),
            anchor_tick: Cell::new(0),
            start_tick: Cell::new(0),
            anchor_utc: Cell::new(0),
        });
        data.mouse_command(1, timeout as u64);
        Ok(Self { data })
    }
    #[cfg(test)]
    pub(crate) fn metrics(&self) -> Metrics {
        self.data.metrics()
    }
    pub(crate) fn run(&self) -> ResultOf<()> {
        let data = &self.data;
        if data.class.get() != 0 {
            return Err("RawInputHost is single-use".into());
        }
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: module(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // SAFETY: fixed class and callback, owner module outlives this pump.
        let atom = unsafe { RegisterClassExW(&class) };
        if atom == 0 {
            return Err(last_error("RegisterClassEx"));
        }
        data.class.set(atom);
        // SAFETY: retained Rc data pointer is installed synchronously at NCCREATE.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                w!("PulseTrace mouse validation"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(class.hInstance),
                Some(Rc::as_ptr(data).cast()),
            )
        }
        .map_err(|e| error("CreateWindowEx", code(e)))?;
        data.window.set(window);
        data.register(false)
            .map_err(|e| error("RegisterRawInputDevices", code(e)))?;
        data.registered.set(true);
        if data.callbacks {
            // SAFETY: current-session notifications for this live owned window.
            data.session_notifications.set(
                unsafe { WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) }.is_ok(),
            );
            data.sync_session();
        }
        // SAFETY: one timer wakes the owner queue; no input polling is performed.
        if unsafe { SetTimer(Some(window), 1, 1000, None) } == 0 {
            return Err(last_error("SetTimer"));
        }
        if !data.callbacks {
            CONTROL.store(window.0 as usize, Ordering::Relaxed);
            // SAFETY: fixed handler posts close only; removed before host release.
            unsafe { SetConsoleCtrlHandler(Some(console_control), true) }
                .map_err(|e| error("SetConsoleCtrlHandler", code(e)))?;
        }
        data.sync_clock();
        data.start_tick.set(data.anchor_tick.get());
        let timestamp = data.anchor_utc.get();
        data.update(|m| m.start_utc_ms = timestamp);
        data.sample_memory();
        data.notify(0, window.0 as u64, 0, 0);
        let (mut last_memory, mut last_session) = (data.start_tick.get(), data.start_tick.get());
        let start = qpc();
        let cpu_start = cpu();
        let mut message = MSG::default();
        loop {
            // SAFETY: initialized owner-thread message buffer; no filter window.
            let result = unsafe { GetMessageW(&mut message, None, 0, 0) }.0;
            if result == -1 {
                data.update(|m| m.message_errors = m.message_errors.wrapping_add(1));
                return Err(last_error("GetMessage"));
            }
            if result == 0 {
                break;
            }
            // SAFETY: successful GetMessage supplied a valid dispatchable message.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let now = tick();
            if now.wrapping_sub(last_memory) >= 1000 {
                data.sample_memory();
                last_memory = now;
                let metrics = data.metrics();
                data.notify(
                    9,
                    metrics.mouse_packets,
                    metrics.keyboard_packets,
                    metrics.read_errors,
                );
                data.notify(1, 0, 0, 0);
            }
            if now.wrapping_sub(last_session) >= 5000 {
                data.sync_session();
                data.verify_registration();
                last_session = now;
            }
            if data.seconds != 0
                && now.wrapping_sub(data.start_tick.get()) >= data.seconds as u64 * 1000
            {
                break;
            }
        }
        data.register(true)
            .map_err(|e| error("Unregister Raw Input", code(e)))?;
        data.registered.set(false);
        let metrics = data.metrics();
        data.notify(
            9,
            metrics.mouse_packets,
            metrics.keyboard_packets,
            metrics.read_errors,
        );
        data.notify(1, 0, 0, 0);
        // SAFETY: remove the timer before final timing/report snapshots.
        let _ = unsafe { KillTimer(Some(window), 1) };
        let end = qpc();
        data.sample_memory();
        let end_utc = utc();
        let cpu_end = cpu();
        data.update(|m| {
            m.end_utc_ms = end_utc;
            m.elapsed_seconds = end.wrapping_sub(start) as f64 / data.frequency as f64;
            m.cpu_seconds = cpu_end.wrapping_sub(cpu_start) as f64 / 1e7;
            m.callback_max_us = m.callback_qpc_max as f64 * 1e6 / data.frequency as f64;
            if m.callback_count != 0 {
                m.callback_mean_us = m.callback_qpc_total as f64 * 1e6
                    / data.frequency as f64
                    / m.callback_count as f64;
            }
        });
        Ok(())
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.data.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    struct MouseOwner(*mut input_state::State);
    impl MouseOwner {
        fn new() -> Self {
            Self(Box::into_raw(Box::new(
                input_state::State::new(0, 1440, 500).unwrap(),
            )))
        }
        fn total(&self, source: usize) -> u64 {
            // SAFETY: fixture reads only between exclusive synthetic input calls.
            match unsafe { &*self.0 } {
                input_state::State::Mouse(mouse) => mouse.lifetime[source].clicks[0],
                _ => unreachable!(),
            }
        }
    }
    impl Drop for MouseOwner {
        fn drop(&mut self) {
            // SAFETY: host/context are declared after this owner and released first.
            drop(unsafe { Box::from_raw(self.0) });
        }
    }
    #[derive(Default)]
    struct Context {
        enabled: Cell<bool>,
        keys: RefCell<Vec<KeyObservation>>,
        events: RefCell<Vec<u32>>,
        reenter: Cell<*const Data>,
    }
    type KeyObservation = (usize, u16, u16, u16, i64);
    unsafe extern "C" fn enabled(context: *mut c_void) -> bool {
        // SAFETY: fixture Rc context is retained through host destruction.
        unsafe { &*context.cast::<Context>() }.enabled.get()
    }
    unsafe extern "C" fn notify(context: *mut c_void, event: u32, _: u64, _: u64, _: u64) {
        // SAFETY: synchronous fixture callback to live shared interior state.
        let context = unsafe { &*context.cast::<Context>() };
        context.events.borrow_mut().push(event);
        if event == 1 && !context.reenter.get().is_null() {
            // SAFETY: retained Rc data, reentrant owner-thread metrics/reset only.
            let data = unsafe { &*context.reenter.get() };
            let _ = data.metrics();
            data.dispatch(HWND::default(), WM_APP + 16, WPARAM(0), LPARAM(0));
        }
    }
    unsafe extern "C" fn keyboard(
        context: *mut c_void,
        device: usize,
        scan: u16,
        flags: u16,
        vk: u16,
        minute: i64,
    ) {
        // SAFETY: copy scalar fixture observation, never retain raw input buffers.
        unsafe { &*context.cast::<Context>() }
            .keys
            .borrow_mut()
            .push((device, scan, flags, vk, minute));
    }
    fn host(owner: &MouseOwner, context: &Rc<Context>) -> Host {
        let host = Host::new(
            owner.0,
            1,
            true,
            true,
            Foreign {
                context: Rc::as_ptr(context) as usize,
                enabled,
                notify,
                keyboard,
            },
        )
        .unwrap();
        host.data.anchor_tick.set(1000);
        host.data.anchor_utc.set(600000);
        host
    }
    fn mouse(flags: u16, device: usize) -> RAWINPUT {
        RAWINPUT {
            header: RAWINPUTHEADER {
                dwType: RIM_TYPEMOUSE.0,
                dwSize: size_of::<RAWINPUT>() as u32,
                hDevice: HANDLE(device as *mut c_void),
                ..Default::default()
            },
            data: RAWINPUT_0 {
                mouse: RAWMOUSE {
                    Anonymous: RAWMOUSE_0 {
                        Anonymous: RAWMOUSE_0_0 {
                            usButtonFlags: flags,
                            usButtonData: 0,
                        },
                    },
                    ..Default::default()
                },
            },
        }
    }
    #[test]
    fn synthetic_packet_gate_time_mapping_and_truncation() {
        let owner = MouseOwner::new();
        let context = Rc::new(Context::default());
        let host = host(&owner, &context);
        let count = size_of::<RAWINPUT>() as u32;
        host.data.process_input(&mouse(1, 42), count, 1100, 1100);
        assert_eq!(owner.total(0), 0);
        assert_eq!(host.metrics().mouse_packets, 1);
        context.enabled.set(true);
        host.data.process_input(&mouse(1, 42), count, 1110, 1110);
        host.data.process_input(&mouse(2, 42), count, 1120, 1120);
        assert_eq!(owner.total(0), 1);
        host.data.process_input(&mouse(1, 0), count, 1130, 1130);
        assert_eq!(owner.total(1), 1);
        let mut packet = RAWINPUT {
            header: RAWINPUTHEADER {
                dwType: RIM_TYPEKEYBOARD.0,
                dwSize: (offset_of!(RAWINPUT, data) + size_of::<RAWKEYBOARD>()) as u32,
                hDevice: HANDLE(42usize as *mut c_void),
                ..Default::default()
            },
            data: RAWINPUT_0 {
                keyboard: RAWKEYBOARD {
                    MakeCode: 30,
                    VKey: 65,
                    ..Default::default()
                },
            },
        };
        host.data
            .process_input(&packet, packet.header.dwSize, 1200, 1190);
        assert_eq!(context.keys.borrow().as_slice(), &[(42, 30, 0, 65, 10)]);
        context.enabled.set(false);
        host.data
            .process_input(&packet, packet.header.dwSize, 1210, 1210);
        assert_eq!(context.keys.borrow().len(), 1);
        context.enabled.set(true);
        packet.data = RAWINPUT_0 {
            keyboard: RAWKEYBOARD {
                MakeCode: 0,
                VKey: 0x25,
                ..Default::default()
            },
        };
        host.data.anchor_tick.set((1u64 << 32) + 1000);
        host.data
            .process_input(&packet, packet.header.dwSize, (1u64 << 32) + 1250, 1240);
        let key = *context.keys.borrow().last().unwrap();
        assert_ne!(key.1, 0);
        assert_eq!(key.4, 10);
        packet.data = RAWINPUT_0 {
            keyboard: RAWKEYBOARD {
                MakeCode: 75,
                Flags: RI_KEY_E0 as u16,
                VKey: 0x25,
                ..Default::default()
            },
        };
        host.data
            .process_input(&packet, packet.header.dwSize, (1u64 << 32) + 1260, 1250);
        assert_eq!(
            context.keys.borrow().last(),
            Some(&(42, 75, RI_KEY_E0 as u16, 0x25, 10))
        );
        let before = host.metrics().read_errors;
        packet.header.dwSize = count + 1;
        host.data.process_input(&packet, count, 1300, 1300);
        packet.header.dwSize = size_of::<RAWINPUTHEADER>() as u32;
        host.data
            .process_input(&packet, packet.header.dwSize, 1300, 1300);
        host.data.process_input(&packet, u32::MAX, 1300, 1300);
        assert_eq!(host.metrics().read_errors, before + 3);
        assert_eq!(host.metrics().keyboard_packets, 4);
    }
    #[test]
    fn reset_flush_callbacks_allow_reentrant_read_and_pair_reset() {
        let owner = MouseOwner::new();
        let context = Rc::new(Context::default());
        let host = host(&owner, &context);
        context.enabled.set(true);
        context.reenter.set(Rc::as_ptr(&host.data));
        host.data
            .process_input(&mouse(1, 42), size_of::<RAWINPUT>() as u32, 1100, 1100);
        assert_eq!(owner.total(0), 1);
        assert_eq!(
            host.data
                .dispatch(HWND::default(), WM_APP + 18, WPARAM(0), LPARAM(0))
                .0,
            1
        );
        assert_eq!(context.events.borrow().as_slice(), &[1, 8]);
        assert_eq!(owner.total(0), 1);
        host.data
            .dispatch(HWND::default(), WM_APP + 17, WPARAM(0), LPARAM(0));
        assert_eq!(owner.total(0), 0);
        assert_eq!(context.events.borrow().last(), Some(&2));
        host.data.dispatch(
            HWND::default(),
            WM_WTSSESSION_CHANGE,
            WPARAM(WTS_SESSION_LOCK as usize),
            LPARAM(0),
        );
        assert!(host.data.session_locked.get());
        host.data.dispatch(
            HWND::default(),
            WM_POWERBROADCAST,
            WPARAM(PBT_APMSUSPEND as usize),
            LPARAM(0),
        );
        assert_eq!(context.events.borrow().last(), Some(&5));
    }
}
