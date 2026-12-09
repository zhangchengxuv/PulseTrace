//! Pure Rust PulseTrace desktop application: Win32 main window, tray,
//! WebView2 UI bridge, campus portal, cloud backup, updates, and CoreService host.
use crate::{
    cloud_archive, cloud_service, core_service,
    desktop_campus::CampusPortalHost,
    desktop_caption::{CaptionBar, caption_point_for, maximize_point_for},
    desktop_i18n::{effective_language, init_language, set_ui_language, ui_text},
    desktop_security::{normalize_abs, strip_verbatim, wide},
    desktop_startup::{
        calibrate_startup_run, read_startup_run, read_startup_task, set_startup_mode,
        write_startup_error,
    },
    desktop_webview::WebViewHost,
    protocol, raw_input_native, update_service,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    ffi::{OsStr, OsString, c_void},
    fs::{self, OpenOptions},
    io::Write,
    mem::size_of,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{
            COLORREF, CloseHandle, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_SUCCESS,
            GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, MAX_PATH, POINT, RECT,
            SetLastError, WPARAM,
        },
        Graphics::Gdi::{
            BeginPaint, ClientToScreen, CreateFontW, CreateSolidBrush, DT_CENTER, DT_LEFT,
            DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteObject, DrawTextW, EndPaint,
            FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, FillRect,
            GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromRect, MonitorFromWindow, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor,
            TRANSPARENT,
        },
        Security::Cryptography::{
            CRYPT_STRING, CRYPT_STRING_BASE64, CRYPT_STRING_STRICT, CryptStringToBinaryA,
        },
        Storage::FileSystem::{
            CreateFileW, DeleteFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
            FILE_SHARE_READ, GetTempFileNameW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
            MoveFileExW, OPEN_ALWAYS,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
            LibraryLoader::GetModuleFileNameW,
            SystemInformation::GetTickCount64,
            Threading::{CreateMutexW, GetCurrentProcessId},
            WindowsProgramming::GetPrivateProfileStringW,
        },
        UI::{
            HiDpi::{
                AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
                GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi,
                SetProcessDpiAwarenessContext,
            },
            Shell::{
                Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT,
                FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog,
                IFileOpenDialog, IFileSaveDialog, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP,
                NIIF_RESPECT_QUIET_TIME, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NOTIFYICONDATAW, SIGDN_FILESYSPATH, Shell_NotifyIconW, ShellExecuteW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CREATESTRUCTW, CS_DBLCLKS, CW_USEDEFAULT, CreatePopupMenu,
                CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
                FindWindowW, GWL_STYLE, GWLP_USERDATA, GetClientRect, GetCursorPos, GetMessageW,
                GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, HTCAPTION, HTMAXBUTTON,
                HTRIGHT, ICON_BIG, ICON_SMALL, IDC_ARROW, IDOK, IDYES, IMAGE_ICON, IsIconic,
                IsWindowVisible, IsZoomed, KillTimer, LR_SHARED, LoadCursorW, LoadIconW,
                LoadImageW, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL,
                MB_YESNO, MF_SEPARATOR, MF_STRING, MINMAXINFO, MSG, MessageBoxW, PM_REMOVE,
                PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
                RegisterWindowMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE,
                SIZE_MAXIMIZED, SIZE_MINIMIZED, SM_CXICON, SM_CXSMICON, SPI_GETWORKAREA, SW_HIDE,
                SW_MAXIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_FRAMECHANGED,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
                SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos,
                ShowWindow, SystemParametersInfoW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
                TranslateMessage, UnregisterClassW, WINDOW_EX_STYLE, WINDOWPLACEMENT, WM_ACTIVATE,
                WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION, WM_EXITSIZEMOVE,
                WM_GETMINMAXINFO, WM_NCCREATE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_PAINT,
                WM_QUERYENDSESSION, WM_SETTINGCHANGE, WM_SHOWWINDOW, WM_SIZE, WM_SYSCOMMAND,
                WM_TIMER, WNDCLASSW, WS_MAXIMIZE, WS_MINIMIZE, WS_OVERLAPPEDWINDOW, WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

const APP_VERSION: &str = env!("PULSETRACE_VERSION");
const TRAY_MESSAGE: u32 = WM_APP + 1;
const RESPONSE_MESSAGE: u32 = WM_APP + 2;
const IDI_PULSETRACE: usize = 101;
const SPLASH_BG: u32 = 0x0014_1211; // RGB(17, 18, 20)
const SPLASH_FG: u32 = 0x00F1_EEEC; // RGB(236, 238, 241)

struct PostedResponse {
    generation: u64,
    json: Value,
}

#[derive(Default)]
struct Options {
    selftest: bool,
    background: bool,
    expect_failure: bool,
    crash_test: bool,
    early_close: bool,
    picker_test: bool,
    cycles: i32,
    core_seconds: i32,
    test_width: i32,
    test_height: i32,
    data: PathBuf,
    page: String,
}

fn tick64() -> u64 {
    // SAFETY: monotonic system clock.
    unsafe { GetTickCount64() }
}

fn mul_div(n: i32, num: u32, den: u32) -> i32 {
    ((n as i64 * num as i64 + (den as i64 / 2)) / den as i64) as i32
}

fn make_lparam(x: i32, y: i32) -> LPARAM {
    LPARAM((((y as u16 as u32) << 16) | (x as u16 as u32)) as isize)
}

fn copy_wide_trunc(dst: &mut [u16], text: &str) {
    dst.fill(0);
    let max = dst.len().saturating_sub(1);
    for (slot, ch) in dst.iter_mut().take(max).zip(text.encode_utf16()) {
        *slot = ch;
    }
}

fn resolve_data_dir(exe_dir: &Path, override_path: &Path) -> Result<PathBuf, String> {
    if !override_path.as_os_str().is_empty() {
        return Ok(normalize_abs(override_path));
    }
    let expected = normalize_abs(&exe_dir.join("data"));
    let marker = exe_dir.join("installed.ini");
    if marker.exists() {
        let mut buf = vec![0u16; 32768];
        let w_marker = wide(marker.as_os_str());
        // SAFETY: reads legacy DataDirectory key from installed.ini (InputFlux or legacy PulseTrace).
        let mut n = unsafe {
            GetPrivateProfileStringW(
                w!("InputFlux"),
                w!("DataDirectory"),
                w!(""),
                Some(&mut buf),
                PCWSTR(w_marker.as_ptr()),
            )
        } as usize;
        if n == 0 {
            // SAFETY: fallback to legacy PulseTrace section in installed.ini.
            n = unsafe {
                GetPrivateProfileStringW(
                    w!("PulseTrace"),
                    w!("DataDirectory"),
                    w!(""),
                    Some(&mut buf),
                    PCWSTR(w_marker.as_ptr()),
                )
            } as usize;
        }
        if n > 0 {
            let old = PathBuf::from(OsString::from_wide(&buf[..n]));
            let old_c = strip_verbatim(fs::canonicalize(&old).unwrap_or_else(|_| old.clone()))
                .to_string_lossy()
                .to_ascii_lowercase();
            let exp_c =
                strip_verbatim(fs::canonicalize(&expected).unwrap_or_else(|_| expected.clone()))
                    .to_string_lossy()
                    .to_ascii_lowercase();
            if !old.is_absolute() || old_c != exp_c {
                return Err("Legacy external data directory requires installer migration. Existing data is preserved.".into());
            }
        }
    }
    Ok(expected)
}

fn maintenance_message() -> u32 {
    // SAFETY: constant NUL-terminated message name.
    unsafe { RegisterWindowMessageW(w!("InputFlux.GracefulUpgradeExit.v1")) }
}

fn legacy_maintenance_message() -> u32 {
    // SAFETY: constant NUL-terminated legacy PulseTrace upgrade message name.
    unsafe { RegisterWindowMessageW(w!("PulseTrace.GracefulUpgradeExit.v1")) }
}

unsafe extern "C" fn cloud_snapshot_callback(
    request: *const u8,
    len: usize,
    _body: *const u8,
    _body_len: usize,
    context: *mut c_void,
    reply: cloud_service::Reply,
    output: *mut c_void,
) {
    // SAFETY: context points to live core_service::Service owned by App's Arc until cloud stops.
    let core = unsafe { &*(context as *const core_service::Service) };
    let res = (|| -> Result<String, String> {
        // SAFETY: request is valid JSON from cloud_service.
        let bytes = unsafe { std::slice::from_raw_parts(request, len) };
        let req: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if req["operation"].as_str() != Some("snapshot") {
            return Err("CLOUD_UNSUPPORTED".into());
        }
        if core.command("flush_now", &json!({"timeout_ms": 10000}))? != true {
            return Err("CLOUD_SNAPSHOT_FLUSH_FAILED".into());
        }
        let (tx, rx) = mpsc::channel();
        core.request(
            json!({"type": "cloud_snapshot", "request_id": 0, "params": {}}),
            Box::new(move |resp| {
                let _ = tx.send(resp);
            }),
        )
        .map_err(|_| "CLOUD_SNAPSHOT_FAILED".to_owned())?;
        let resp = rx
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| "CLOUD_SNAPSHOT_TIMEOUT".to_owned())?;
        if resp["ok"] != true {
            return Err("CLOUD_SNAPSHOT_FAILED".into());
        }
        let dir = resp["data"]["directory"]
            .as_str()
            .ok_or("CLOUD_SNAPSHOT_FAILED")?;
        Ok(dir.to_owned())
    })();
    match res {
        Ok(dir) => {
            // SAFETY: synchronous noexcept reply to cloud_service.
            unsafe { reply(true, 0, dir.as_ptr(), dir.len(), output) };
        }
        Err(err) => {
            // SAFETY: synchronous noexcept reply to cloud_service.
            unsafe { reply(false, 0, err.as_ptr(), err.len(), output) };
        }
    }
}

struct App {
    instance: HINSTANCE,
    window: HWND,
    data: PathBuf,
    exe_dir: PathBuf,
    exe_file: PathBuf,
    test_summary_png: PathBuf,
    startup_task: Value,
    core: Option<Arc<core_service::Service>>,
    cloud: Option<Arc<cloud_service::Service>>,
    updates: Option<update_service::Service>,
    web: Option<WebViewHost>,
    portal: Option<CampusPortalHost>,
    campus_runtime_status: String,
    caption: CaptionBar,
    exit_thread: Option<JoinHandle<()>>,
    instance_mutex: HANDLE,
    data_lock: HANDLE,
    ending_session: Arc<AtomicBool>,
    maximized: bool,
    zen_streaming: bool,
    zen_fullscreen: bool,
    zen_placement: WINDOWPLACEMENT,
    zen_style: isize,
    zen_minimize_request: Value,
    expect_failure: bool,
    failure_observed: bool,
    shutdown_verified: bool,
    crash_test: bool,
    crash_done: bool,
    tray_added: bool,
    background_tray_pending: bool,
    exiting: bool,
    finalizing: bool,
    selftest: bool,
    pending_open: bool,
    preview_started: bool,
    preview_done: bool,
    preview_ok: bool,
    frame_captured: bool,
    self_stage: i32,
    ready_count: i32,
    ping_count: i32,
    cycles: i32,
    recoveries: i32,
    core_seconds: i32,
    start_tick: u64,
    stage_tick: u64,
    final_tick: u64,
    last_tray_attempt: u64,
    tray_recovery_checked: bool,
    diagnostic: String,
    last_tray_state: String,
    test_page: String,
    pending_page: String,
    taskbar_message: u32,
    maint_message: u32,
    minimize_test_done: bool,
    hidden_check_started: bool,
    hidden_check_done: bool,
    hidden_ui_ok: bool,
    picker_test: bool,
    nid: NOTIFYICONDATAW,
    log_path: PathBuf,
}

impl App {
    fn new(instance: HINSTANCE, options: &Options) -> Self {
        Self {
            instance,
            window: HWND::default(),
            data: PathBuf::new(),
            exe_dir: PathBuf::new(),
            exe_file: PathBuf::new(),
            test_summary_png: PathBuf::new(),
            startup_task: json!({"available": false, "registered": false, "enabled": false}),
            core: None,
            cloud: None,
            updates: None,
            web: None,
            portal: None,
            campus_runtime_status: String::new(),
            caption: CaptionBar::default(),
            exit_thread: None,
            instance_mutex: HANDLE::default(),
            data_lock: HANDLE::default(),
            ending_session: Arc::new(AtomicBool::new(false)),
            maximized: false,
            zen_streaming: false,
            zen_fullscreen: false,
            zen_placement: WINDOWPLACEMENT::default(),
            zen_style: 0,
            zen_minimize_request: Value::Null,
            expect_failure: options.expect_failure,
            failure_observed: false,
            shutdown_verified: true,
            crash_test: options.crash_test,
            crash_done: false,
            tray_added: false,
            background_tray_pending: options.background,
            exiting: false,
            finalizing: false,
            selftest: options.selftest,
            pending_open: false,
            preview_started: false,
            preview_done: false,
            preview_ok: false,
            frame_captured: false,
            self_stage: 0,
            ready_count: 0,
            ping_count: 0,
            cycles: options.cycles,
            recoveries: 0,
            core_seconds: options.core_seconds,
            start_tick: tick64(),
            stage_tick: 0,
            final_tick: 0,
            last_tray_attempt: 0,
            tray_recovery_checked: false,
            diagnostic: String::new(),
            last_tray_state: String::new(),
            test_page: options.page.clone(),
            pending_page: String::new(),
            taskbar_message: 0,
            maint_message: maintenance_message(),
            minimize_test_done: false,
            hidden_check_started: false,
            hidden_check_done: false,
            hidden_ui_ok: false,
            picker_test: options.picker_test,
            nid: NOTIFYICONDATAW::default(),
            log_path: PathBuf::new(),
        }
    }

    fn diagnostic(&mut self, text: &str) {
        self.diagnostic = text.to_owned();
        if text.contains("failed") {
            self.failure_observed = true;
        }
        if !self.log_path.as_os_str().is_empty() {
            if fs::metadata(&self.log_path).is_ok_and(|m| m.len() > 1024 * 1024) {
                let prev = self.data.join("logs").join("desktop.previous.log");
                let _ = fs::rename(&self.log_path, prev);
            }
            if let Ok(mut f) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.log_path)
            {
                let _ = writeln!(f, "{} {text}", raw_input_native::utc());
            }
        }
        if !self.window.is_invalid() {
            // SAFETY: live main window.
            unsafe {
                let _ = InvalidateRect(Some(self.window), None, true);
            }
        }
    }

    fn appearance(&self) -> Value {
        let st = self.caption.state();
        json!({
            "transparency": st["transparency"],
            "reduced_motion": st["reduced_motion"],
            "active": st["active"],
            "dark": st["dark"],
        })
    }

    fn core_status(&self) -> Value {
        self.core
            .as_ref()
            .and_then(|c| c.command("status", &Value::Null).ok())
            .unwrap_or_else(|| json!({}))
    }

    fn save_window(&self) {
        if self.window.is_invalid() {
            return;
        }
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let ok = if self.zen_fullscreen {
            placement = self.zen_placement;
            true
        } else {
            // SAFETY: live main window and initialized WINDOWPLACEMENT.
            unsafe { GetWindowPlacement(self.window, &mut placement) }.is_ok()
        };
        if ok {
            let r = placement.rcNormalPosition;
            let _ = fs::write(
                self.data.join("window.json"),
                json!({
                    "left": r.left,
                    "top": r.top,
                    "width": r.right - r.left,
                    "height": r.bottom - r.top,
                    "maximized": self.maximized,
                })
                .to_string(),
            );
        }
    }

    fn set_zen_fullscreen(&mut self, enabled: bool) -> bool {
        if enabled == self.zen_fullscreen {
            return true;
        }
        let hwnd = self.window;
        let change_style = |style: isize| -> bool {
            // SAFETY: standard SetWindowLongPtrW error-check pattern.
            unsafe {
                SetLastError(ERROR_SUCCESS);
                SetWindowLongPtrW(hwnd, GWL_STYLE, style) != 0 || GetLastError() == ERROR_SUCCESS
            }
        };
        if !enabled {
            let mask = !((WS_MINIMIZE.0 | WS_MAXIMIZE.0) as isize);
            if !change_style(self.zen_style & mask) {
                return false;
            }
            self.zen_fullscreen = false;
            if let Some(web) = &self.web {
                web.set_fullscreen_layout(false);
            }
            // SAFETY: restores window frame and placement.
            let (framed, restored) = unsafe {
                let f = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                )
                .is_ok();
                let r = SetWindowPlacement(hwnd, &self.zen_placement).is_ok();
                self.maximized = IsZoomed(hwnd).as_bool();
                (f, r)
            };
            return framed && restored;
        }
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        self.zen_placement.length = size_of::<WINDOWPLACEMENT>() as u32;
        // SAFETY: reads current placement and monitor bounds.
        let prep_ok = unsafe {
            !IsIconic(hwnd).as_bool()
                && GetWindowPlacement(hwnd, &mut self.zen_placement).is_ok()
                && GetMonitorInfoW(
                    MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                    &mut screen,
                )
                .as_bool()
        };
        if !prep_ok {
            return false;
        }
        // SAFETY: reads current style.
        self.zen_style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
        self.zen_fullscreen = true;
        // SAFETY: restores zoomed window before switching to borderless popup.
        unsafe {
            if IsZoomed(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
        }
        let popup_style = (self.zen_style & !((WS_OVERLAPPEDWINDOW.0 | WS_MAXIMIZE.0) as isize))
            | (WS_POPUP.0 as isize);
        if change_style(popup_style) {
            if let Some(web) = &self.web {
                web.set_fullscreen_layout(true);
            }
            let b = screen.rcMonitor;
            // SAFETY: positions borderless window over full monitor.
            if unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    b.left,
                    b.top,
                    b.right - b.left,
                    b.bottom - b.top,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                )
            }
            .is_ok()
            {
                return true;
            }
        }
        self.set_zen_fullscreen(false);
        false
    }

    fn publish_zen_sample(&self) {
        if self.zen_streaming
            && let (Some(web), Some(core)) = (&self.web, &self.core)
            && web.ready()
            // SAFETY: read-only window visibility check.
            && unsafe { IsWindowVisible(self.window).as_bool() && !IsIconic(self.window).as_bool() }
            && let Ok(sample) = core.command("zen_sample", &Value::Null)
        {
            web.post(&json!({"type": "zen_sample", "data": sample}));
        }
    }

    fn tray(&mut self) {
        self.last_tray_attempt = tick64();
        // SAFETY: loads app icon resource 101.
        let icon = unsafe { LoadIconW(Some(self.instance), PCWSTR(IDI_PULSETRACE as *const u16)) }
            .unwrap_or_default();
        self.nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: icon,
            ..Default::default()
        };
        copy_wide_trunc(&mut self.nid.szTip, ui_text("tray.paused"));
        // SAFETY: registers/updates system tray icon for live main window.
        self.tray_added = unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &self.nid).as_bool()
                || Shell_NotifyIconW(NIM_ADD, &self.nid).as_bool()
        };
        if self.tray_added && self.background_tray_pending {
            self.background_tray_pending = false;
            self.diagnostic("Background startup: tray ready");
        }
        self.last_tray_state.clear();
    }

    fn open(&mut self) {
        if self.exiting {
            return;
        }
        // SAFETY: shows and activates main window.
        unsafe {
            let _ = ShowWindow(
                self.window,
                if !self.zen_fullscreen && self.maximized {
                    SW_MAXIMIZE
                } else {
                    SW_RESTORE
                },
            );
            let _ = SetForegroundWindow(self.window);
        }
        if let Some(web) = &self.web {
            if web.closing() {
                self.pending_open = true;
                return;
            }
            self.pending_open = false;
            web.open();
            if web.closing() {
                self.pending_open = true;
            }
        }
    }

    fn hide(&mut self) {
        if self.exiting {
            return;
        }
        if !self.tray_added {
            self.tray();
        }
        if !self.tray_added {
            self.diagnostic("Tray unavailable; keeping window visible");
            return;
        }
        self.zen_streaming = false;
        if self.zen_fullscreen {
            self.set_zen_fullscreen(false);
        }
        self.save_window();
        if let Some(portal) = &self.portal {
            portal.hide();
        }
        if let Some(web) = &self.web {
            web.close();
        }
        // SAFETY: hides main window to tray.
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
        self.diagnostic("Window hidden; WebView2 controller closed; core retained");
    }

    fn notify_campus(&mut self, event: &Value) {
        if self.selftest || self.exiting || event["type"].as_str() != Some("snapshot_saved") {
            return;
        }
        let notice = &event["notice"];
        if notice.as_object().is_none_or(|m| m.is_empty()) {
            return;
        }
        let ctx = self
            .core
            .as_ref()
            .and_then(|c| c.command("campus_portal_context", &Value::Null).ok())
            .unwrap_or_else(|| json!({}));
        if ctx["enabled"] != true || ctx["origin"] != event["portal_origin"] {
            return;
        }
        let settings = &self.core_status()["config"]["campus_alerts"];
        let free = notice["low_free"] == true && settings["free_enabled"] == true;
        let balance = notice["low_balance"] == true && settings["balance_enabled"] == true;
        if !free && !balance {
            return;
        }
        if !self.tray_added {
            self.tray();
        }
        if !self.tray_added {
            return;
        }
        let mut notif = self.nid;
        notif.uFlags = NIF_INFO;
        notif.dwInfoFlags = NIIF_WARNING | NIIF_RESPECT_QUIET_TIME;
        copy_wide_trunc(&mut notif.szInfoTitle, ui_text("campus.alert_title"));
        copy_wide_trunc(
            &mut notif.szInfo,
            ui_text(if free && balance {
                "campus.alert_both"
            } else if free {
                "campus.alert_low_free"
            } else {
                "campus.alert_low_balance"
            }),
        );
        // SAFETY: posts tray balloon notification on registered icon.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &notif);
        }
    }

    fn save_summary_png(&self, encoded: &str) -> Result<bool, String> {
        let mut count = 0u32;
        let flags = CRYPT_STRING(CRYPT_STRING_BASE64.0 | CRYPT_STRING_STRICT.0);
        // SAFETY: first call queries decoded byte length.
        if unsafe { CryptStringToBinaryA(encoded.as_bytes(), flags, None, &mut count, None, None) }
            .is_err()
        {
            return Err("Invalid summary image".into());
        }
        let mut bytes = vec![0u8; count as usize];
        // SAFETY: `bytes` has queried capacity.
        if unsafe {
            CryptStringToBinaryA(
                encoded.as_bytes(),
                flags,
                Some(bytes.as_mut_ptr()),
                &mut count,
                None,
                None,
            )
        }
        .is_err()
            || count < 33
            || &bytes[..8] != b"\x89PNG\r\n\x1a\n"
            || &bytes[12..16] != b"IHDR"
        {
            return Err("Invalid summary image".into());
        }
        let dim =
            |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        if dim(16) == 0 || dim(16) > 1600 || dim(20) == 0 || dim(20) > 1600 {
            return Err("Invalid summary dimensions".into());
        }
        let path = if !self.test_summary_png.as_os_str().is_empty() {
            self.test_summary_png.clone()
        } else {
            // SAFETY: standard FileSaveDialog COM interaction on UI STA thread.
            let dialog: IFileSaveDialog =
                unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) }
                    .map_err(|_| "Cannot open PNG save dialog".to_owned())?;
            let filters = [COMDLG_FILTERSPEC {
                pszName: w!("PNG"),
                pszSpec: w!("*.png"),
            }];
            // SAFETY: configures dialog options and shows modal Save dialog.
            unsafe {
                let _ = dialog.SetFileTypes(&filters);
                let _ = dialog
                    .SetOptions(FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST);
                let _ = dialog.SetDefaultExtension(w!("png"));
                let _ = dialog.SetFileName(w!("InputFlux-summary.png"));
                match dialog.Show(Some(self.window)) {
                    Ok(()) => {}
                    Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(false),
                    Err(_) => return Err("Cannot resolve PNG file path".into()),
                }
                let item = dialog
                    .GetResult()
                    .map_err(|_| "Cannot resolve PNG file path".to_owned())?;
                let pw = item
                    .GetDisplayName(SIGDN_FILESYSPATH)
                    .map_err(|_| "Cannot resolve PNG file path".to_owned())?;
                let s = pw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(pw.0.cast()));
                PathBuf::from(s)
            }
        };
        if !path
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            return Err("Select a PNG file".into());
        }
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let w_parent = wide(parent.as_os_str());
        let mut temp = [0u16; MAX_PATH as usize];
        // SAFETY: generates unique temp filename in destination directory.
        if unsafe { GetTempFileNameW(PCWSTR(w_parent.as_ptr()), w!("PT"), 0, &mut temp) } == 0 {
            return Err("Cannot create PNG output".into());
        }
        let len = temp.iter().position(|&c| c == 0).unwrap_or(temp.len());
        let temp_path = PathBuf::from(OsString::from_wide(&temp[..len]));
        let w_temp = wide(temp_path.as_os_str());
        let w_dest = wide(path.as_os_str());
        if fs::write(&temp_path, &bytes[..count as usize]).is_err() {
            let _ = fs::remove_file(&temp_path);
            return Err("Cannot write PNG output".into());
        }
        // SAFETY: atomically replaces destination PNG file.
        if unsafe {
            MoveFileExW(
                PCWSTR(w_temp.as_ptr()),
                PCWSTR(w_dest.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .is_err()
        {
            // SAFETY: best-effort cleanup of temp file.
            unsafe {
                let _ = DeleteFileW(PCWSTR(w_temp.as_ptr()));
            }
            return Err("Cannot write PNG output".into());
        }
        Ok(true)
    }

    fn quit(&mut self) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        if let Some(portal) = &self.portal {
            portal.close();
        }
        self.save_window();
        self.diagnostic("Stopping capture and flushing SQLite");
        if let Some(h) = self.exit_thread.take() {
            let _ = h.join();
        }
        let cloud = self.cloud.clone();
        let core = self.core.clone();
        let ending = self.ending_session.clone();
        let hwnd = self.window.0 as usize;
        self.exit_thread = Some(thread::spawn(move || {
            if let Some(c) = cloud {
                c.stop();
            }
            let ready = core.as_ref().is_none_or(|c| c.prepare_stop());
            let force = ready || ending.load(Ordering::SeqCst);
            if force && let Some(c) = core {
                c.stop();
            }
            // SAFETY: posts exit-preparation completion back to UI thread.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd as *mut c_void)),
                    WM_APP + 52,
                    WPARAM(if force { 0 } else { 1 }),
                    LPARAM(0),
                );
            }
        }));
    }

    fn campus_event(rc: &Rc<RefCell<Self>>, event: Value) {
        let (web_gen, hwnd, core) = {
            let mut s = rc.borrow_mut();
            if s.web.is_none() {
                return;
            }
            let origin = s
                .core
                .as_ref()
                .and_then(|c| c.command("campus_portal_context", &Value::Null).ok())
                .and_then(|v| v["origin"].as_str().map(str::to_owned))
                .unwrap_or_default();
            if let Some(ev_origin) = event.get("portal_origin").and_then(Value::as_str)
                && ev_origin != origin
            {
                return;
            }
            s.campus_runtime_status = event["type"].as_str().unwrap_or("").to_owned();
            if event["type"].as_str() != Some("campus_snapshot") {
                if let Some(web) = &s.web {
                    web.post(&json!({"type": "campus_event", "ok": true, "data": event}));
                }
                return;
            }
            (
                s.web.as_ref().map_or(0, |w| w.generation()),
                s.window.0 as usize,
                s.core.clone(),
            )
        };
        if let Some(core) = core
            && let Err(e) = core.save_campus_snapshot(
                event["snapshot"].clone(),
                Box::new(move |resp| {
                    let ok = resp["ok"] == true;
                    let mut payload = json!({
                        "type": "campus_event",
                        "ok": ok,
                        "data": {"type": if ok { "snapshot_saved" } else { "snapshot_failed" }},
                    });
                    if ok {
                        payload["data"]["snapshot"] = resp["data"]["snapshot"].clone();
                        payload["data"]["portal_origin"] =
                            resp["data"]["snapshot"]["portal_origin"].clone();
                        payload["data"]["alerts"] = resp["data"]["alerts"].clone();
                        payload["data"]["notice"] = resp["data"]["notice"].clone();
                    } else {
                        payload["data"]["error"] = resp["error"]["message"].clone();
                    }
                    let boxed = Box::into_raw(Box::new(PostedResponse {
                        generation: web_gen,
                        json: payload,
                    }));
                    // SAFETY: transfers boxed PostedResponse to UI thread via RESPONSE_MESSAGE.
                    if unsafe {
                        PostMessageW(
                            Some(HWND(hwnd as *mut c_void)),
                            RESPONSE_MESSAGE,
                            WPARAM(0),
                            LPARAM(boxed as isize),
                        )
                    }
                    .is_err()
                    {
                        // SAFETY: PostMessageW failed; reclaim boxed allocation.
                        unsafe { drop(Box::from_raw(boxed)) };
                    }
                }),
            )
            && let Some(web) = &rc.borrow().web
        {
            web.post(&json!({"type": "campus_event", "ok": false, "data": {"kind": "snapshot_failed", "error": e}}));
        }
    }

    fn open_campus(rc: &Rc<RefCell<Self>>, background: bool) -> Result<(), String> {
        let context = rc
            .borrow()
            .core
            .as_ref()
            .ok_or("Core unavailable")?
            .command("campus_portal_context", &Value::Null)?;
        if context["enabled"] != true {
            return Err("Enable campus monitoring and save the portal URL first".into());
        }
        let url = context["portal_url"].as_str().unwrap_or("").to_owned();
        if url.is_empty() {
            return Err("Configure a campus portal URL first".into());
        }
        let origins: Vec<String> = context["allowed_origins"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let refresh = context["refresh_minutes"].as_u64().unwrap_or(5) as u32;
        let rule = context["rule"].clone();
        let need_create = rc.borrow().portal.is_none();
        if need_create {
            let (instance, data, exe_dir) = {
                let s = rc.borrow();
                (s.instance, s.data.clone(), s.exe_dir.clone())
            };
            let weak_ev = Rc::downgrade(rc);
            let weak_diag = Rc::downgrade(rc);
            let host = CampusPortalHost::new(
                instance,
                data,
                exe_dir,
                Rc::new(move |ev| {
                    if let Some(app) = weak_ev.upgrade() {
                        Self::campus_event(&app, ev);
                    }
                }),
                Rc::new(move |msg| {
                    if let Some(app) = weak_diag.upgrade() {
                        app.borrow_mut().diagnostic(&format!("Campus: {msg}"));
                    }
                }),
            );
            rc.borrow_mut().portal = Some(host);
        }
        let portal = rc.borrow().portal.as_ref().map(CampusPortalHost::handle);
        portal
            .ok_or_else(|| "Campus portal unavailable".to_owned())?
            .open(&url, refresh, rule, origins, background)
    }

    fn menu(rc: &Rc<RefCell<Self>>) {
        let hwnd = rc.borrow().window;
        // SAFETY: creates, displays, and destroys transient Win32 tray context menu.
        let id = unsafe {
            let Ok(m) = CreatePopupMenu() else {
                return;
            };
            for (cmd, key) in [
                (1usize, "tray.open"),
                (2, "tray.start"),
                (3, "tray.pause"),
                (4, "tray.today"),
                (5, "tray.settings"),
            ] {
                let w_txt = wide(OsStr::new(ui_text(key)));
                let _ = AppendMenuW(m, MF_STRING, cmd, PCWSTR(w_txt.as_ptr()));
            }
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
            let w_exit = wide(OsStr::new(ui_text("tray.exit")));
            let _ = AppendMenuW(m, MF_STRING, 6, PCWSTR(w_exit.as_ptr()));
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let chosen = TrackPopupMenu(
                m,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                Some(0),
                hwnd,
                None,
            )
            .0;
            let _ = DestroyMenu(m);
            chosen
        };
        if matches!(id, 1 | 4 | 5) {
            let mut s = rc.borrow_mut();
            s.open();
            if let Some(web) = &s.web
                && web.ready()
            {
                web.post(&json!({"type": "navigate", "page": if id == 5 { "settings" } else { "dashboard" }}));
            }
        } else if id == 2 || id == 3 {
            let _ = Self::command(
                rc,
                json!({"type": "set_monitoring", "request_id": 0u64, "params": {"enabled": id == 2}}),
            );
        } else if id == 6 {
            rc.borrow_mut().quit();
        }
    }

    fn command(rc: &Rc<RefCell<Self>>, request: Value) -> Result<(), String> {
        if rc.borrow().exiting {
            return Ok(());
        }
        protocol::validate(&request)?;
        let kind = request["type"].as_str().unwrap_or("").to_owned();
        let req_id = request["request_id"].clone();
        let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

        match kind.as_str() {
            "set_zen_stream" => {
                let mut s = rc.borrow_mut();
                // SAFETY: read-only window visibility check.
                let vis =
                    unsafe { IsWindowVisible(s.window).as_bool() && !IsIconic(s.window).as_bool() };
                s.zen_streaming = params["enabled"] == true && vis;
                s.publish_zen_sample();
                return Ok(());
            }
            "set_zen_fullscreen" => {
                let mut s = rc.borrow_mut();
                let enabled = params["enabled"] == true;
                if (enabled && !s.zen_streaming) || !s.set_zen_fullscreen(enabled) {
                    return Err("Pulse mode fullscreen failed".into());
                }
                if let Some(web) = &s.web {
                    web.post(&json!({"type": "response", "request_id": req_id, "ok": true, "data": {"fullscreen": s.zen_fullscreen}}));
                }
                return Ok(());
            }
            "selftest_zen" => {
                let mut s = rc.borrow_mut();
                if !s.selftest {
                    return Err("Pulse mode self-test disabled".into());
                }
                let action = params["action"].as_str().unwrap_or("");
                if action == "minimize" {
                    if s.self_stage != 0 || s.minimize_test_done || !s.zen_streaming {
                        return Err("Pulse mode minimize self-test unavailable".into());
                    }
                    s.zen_minimize_request = req_id;
                    s.minimize_test_done = true;
                    s.self_stage = 2;
                    s.stage_tick = tick64();
                    let hwnd = s.window;
                    drop(s);
                    // SAFETY: sends SC_MINIMIZE to own test window.
                    unsafe {
                        SendMessageW(
                            hwnd,
                            WM_SYSCOMMAND,
                            Some(WPARAM(SC_MINIMIZE as usize)),
                            Some(LPARAM(0)),
                        );
                    }
                    return Ok(());
                }
                // SAFETY: read-only window DPI query.
                let dpi = unsafe { GetDpiForWindow(s.window) } as f64;
                let zoom = if action == "reset" {
                    1.0
                } else if action == "125" {
                    120.0 / dpi
                } else {
                    144.0 / dpi
                };
                if !s.web.as_ref().is_some_and(|w| w.set_test_zoom(zoom)) {
                    return Err("Cannot change self-test rasterization scale".into());
                }
                if let Some(web) = &s.web {
                    web.post(&json!({"type": "response", "request_id": req_id, "ok": true}));
                }
                return Ok(());
            }
            "get_zen_day" => {
                if !rc.borrow().zen_streaming {
                    return Err("Pulse mode is hidden".into());
                }
            }
            "save_summary_png" => {
                let saved = rc
                    .borrow()
                    .save_summary_png(params["png"].as_str().unwrap_or(""))?;
                if let Some(web) = &rc.borrow().web {
                    web.post(&json!({"type": "response", "request_id": req_id, "ok": true, "data": {"saved": saved}}));
                }
                return Ok(());
            }
            k if k.starts_with("cloud_") => {
                let (cloud, secure, selftest, hwnd, lang) = {
                    let s = rc.borrow();
                    (
                        s.cloud.clone(),
                        s.web.as_ref().is_some_and(|w| w.secure_forms()),
                        s.selftest,
                        s.window,
                        s.core_status()["config"]["language"]
                            .as_str()
                            .unwrap_or("system")
                            .to_owned(),
                    )
                };
                let res = (|| -> Result<Value, String> {
                    let cloud = cloud.ok_or("CLOUD_UNAVAILABLE")?;
                    if kind == "cloud_configure" && !secure {
                        return Err("CLOUD_WEBVIEW_RUNTIME_REQUIRED".into());
                    }
                    if kind == "cloud_confirm_restore" {
                        let st = cloud.command("cloud_status", &Value::Null)?;
                        if selftest
                            || st["restore_token"].as_str().unwrap_or("")
                                != params["token"].as_str().unwrap_or("")
                        {
                            return Err("CLOUD_RESTORE_CONFIRM_REQUIRED".into());
                        }
                        set_ui_language(&lang);
                        let w_msg = wide(OsStr::new(ui_text("cloud.confirm_notice")));
                        // SAFETY: modal confirmation dialog on UI thread.
                        let ans = unsafe {
                            MessageBoxW(
                                Some(hwnd),
                                PCWSTR(w_msg.as_ptr()),
                                w!("InputFlux"),
                                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                            )
                        };
                        if ans != IDYES {
                            return Ok(json!({"cancelled": true}));
                        }
                    }
                    let mut out = cloud.command(&kind, &params)?;
                    if kind == "cloud_status" {
                        out["secure_forms"] = json!(secure);
                    }
                    Ok(out)
                })();
                if let Some(web) = &rc.borrow().web {
                    match res {
                        Ok(data) => web.post(&json!({"type": "response", "request_id": req_id, "ok": true, "data": data})),
                        Err(err) => {
                            let code = if err.starts_with("CLOUD_")
                                && err.len() <= 80
                                && err.bytes().all(|b| b == b'_' || b.is_ascii_uppercase())
                            {
                                err
                            } else {
                                "CLOUD_REQUEST_FAILED".into()
                            };
                            web.post(&json!({"type": "response", "request_id": req_id, "ok": false, "error": {"code": code, "message": "Cloud operation rejected"}}));
                        }
                    }
                }
                return Ok(());
            }
            "get_update_status" | "check_updates" | "download_update" | "cancel_update"
            | "open_update_folder" | "open_release_page" | "install_update" => {
                let res = (|| -> Result<Value, String> {
                    let s = rc.borrow();
                    let updates = s.updates.as_ref().ok_or("Update service unavailable")?;
                    match kind.as_str() {
                        "check_updates" => {
                            let cfg = &s.core_status()["config"];
                            updates.command(
                                "check",
                                &json!({
                                    "channel": cfg["update_channel"].as_str().unwrap_or("stable"),
                                    "source": cfg["update_source"].as_str().unwrap_or("auto"),
                                }),
                            )?;
                        }
                        "download_update" => {
                            updates.command("download", &Value::Null)?;
                        }
                        "cancel_update" => {
                            updates.command("cancel", &Value::Null)?;
                        }
                        "install_update" => {
                            return Err("Automatic installation disabled: PulseTrace publisher signing identity is not configured. Use the verified download folder for manual installation.".into());
                        }
                        "open_update_folder" | "open_release_page" => {
                            let folder = s.data.join("updates");
                            let _ = fs::create_dir_all(&folder);
                            let target = if kind == "open_update_folder" {
                                folder.to_string_lossy().into_owned()
                            } else {
                                updates
                                    .command("release_page", &Value::Null)?
                                    .as_str()
                                    .unwrap_or("")
                                    .to_owned()
                            };
                            let w_target = wide(OsStr::new(&target));
                            // SAFETY: launches ShellExecuteW open on folder or verified release URL.
                            let h = unsafe {
                                ShellExecuteW(
                                    Some(s.window),
                                    w!("open"),
                                    PCWSTR(w_target.as_ptr()),
                                    PCWSTR::null(),
                                    PCWSTR::null(),
                                    SW_SHOWNORMAL,
                                )
                            };
                            if (h.0 as isize) <= 32 {
                                return Err("Cannot open update location".into());
                            }
                        }
                        _ => {}
                    }
                    updates.command("status", &Value::Null)
                })();
                if let Some(web) = &rc.borrow().web {
                    match res {
                        Ok(data) => web.post(&json!({"type": "response", "request_id": req_id, "ok": true, "data": data})),
                        Err(e) => web.post(&json!({"type": "response", "request_id": req_id, "ok": false, "error": {"code": "UPDATE_ERROR", "message": e}})),
                    }
                }
                return Ok(());
            }
            "selftest_failure" => {
                let mut s = rc.borrow_mut();
                if !s.selftest {
                    return Err("Selftest diagnostics disabled".into());
                }
                s.diagnostic(&format!(
                    "SELFTEST FAIL: {}",
                    params["message"].as_str().unwrap_or("")
                ));
                s.quit();
                return Ok(());
            }
            "selftest_snapshot" => {
                let (generation, file) = {
                    let s = rc.borrow();
                    if !s.selftest {
                        return Err("Selftest capture is disabled in normal operation".into());
                    }
                    let phase = params["phase"].as_str().unwrap_or("");
                    if let Some(metrics) = params.get("metrics") {
                        let mfile = s.data.join("logs").join(if phase == "navigation" {
                            "navigation-metrics.json"
                        } else {
                            "scroll-metrics.json"
                        });
                        let text =
                            serde_json::to_string_pretty(metrics).map_err(|e| e.to_string())?;
                        fs::write(mfile, text).map_err(|_| "Cannot save selftest metrics")?;
                    }
                    (
                        s.web.as_ref().map_or(0, |w| w.generation()),
                        s.data
                            .join("logs")
                            .join(format!("selftest-toolbar-{phase}.png")),
                    )
                };
                let weak = Rc::downgrade(rc);
                if let Some(web) = &rc.borrow().web {
                    web.capture_preview(
                        &file,
                        Box::new(move |ok| {
                            if let Some(app) = weak.upgrade()
                                && let Some(w) = &app.borrow().web
                                && w.generation() == generation
                            {
                                w.post(&json!({"type": "response", "request_id": req_id, "ok": ok, "data": {"captured": ok}, "error": {"message": "Selftest capture failed"}}));
                            }
                        }),
                    );
                }
                return Ok(());
            }
            "open_campus_portal" | "campus_rescan" | "campus_pick_field" => {
                let res = (|| -> Result<(), String> {
                    if kind == "open_campus_portal" {
                        Self::open_campus(rc, false)?;
                    } else if kind == "campus_rescan" {
                        let rule = rc
                            .borrow()
                            .core
                            .as_ref()
                            .ok_or("Core unavailable")?
                            .command("campus_portal_context", &Value::Null)?["rule"]
                            .clone();
                        let portal = rc
                            .borrow()
                            .portal
                            .as_ref()
                            .map(CampusPortalHost::handle)
                            .ok_or("Open the campus portal first")?;
                        portal.update_rule(rule);
                        portal.rescan()?;
                    } else {
                        let ctx = rc
                            .borrow()
                            .core
                            .as_ref()
                            .ok_or("Core unavailable")?
                            .command("campus_portal_context", &Value::Null)?;
                        let need_open = rc
                            .borrow()
                            .portal
                            .as_ref()
                            .is_none_or(|p| !p.matches_scope(&ctx));
                        if need_open {
                            Self::open_campus(rc, false)?;
                        }
                        let field = params["field"].as_str().ok_or("Invalid field")?;
                        let portal = rc
                            .borrow()
                            .portal
                            .as_ref()
                            .map(CampusPortalHost::handle)
                            .ok_or("Open the campus portal first")?;
                        portal.pick(field)?;
                    }
                    Ok(())
                })();
                if let Some(web) = &rc.borrow().web {
                    match res {
                        Ok(()) => web.post(&json!({"type": "response", "request_id": req_id, "ok": true, "data": {"opened": true}})),
                        Err(e) => web.post(&json!({"type": "response", "request_id": req_id, "ok": false, "error": {"code": "CAMPUS_PORTAL_FAILED", "message": e}})),
                    }
                }
                return Ok(());
            }
            "exit" => {
                rc.borrow_mut().quit();
                return Ok(());
            }
            "hide" => {
                rc.borrow_mut().hide();
                return Ok(());
            }
            "open_monthly_folder" | "open_data_folder" => {
                let s = rc.borrow();
                let path = if kind == "open_monthly_folder" {
                    s.data.join("network-months")
                } else {
                    s.data.clone()
                };
                let _ = fs::create_dir_all(&path);
                let w_path = wide(path.as_os_str());
                // SAFETY: opens local data folder in Explorer.
                let h = unsafe {
                    ShellExecuteW(
                        Some(s.window),
                        w!("open"),
                        PCWSTR(w_path.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    )
                };
                if (h.0 as isize) <= 32 {
                    return Err("Cannot open monthly archive folder".into());
                }
                if let Some(web) = &s.web {
                    web.post(&json!({"type": "response", "request_id": req_id, "ok": true, "data": {"opened": true}}));
                }
                return Ok(());
            }
            "get_autostart" | "set_autostart" => {
                let mode = if kind == "set_autostart" && params["enabled"] == true {
                    params["method"].as_str().unwrap_or("run")
                } else {
                    "off"
                };
                let res = (|| -> Result<Value, String> {
                    let mut s = rc.borrow_mut();
                    if kind == "set_autostart" {
                        if s.selftest {
                            return Err("Autostart is disabled in the isolated self-test".into());
                        }
                        s.startup_task = set_startup_mode(mode, &s.exe_file, &s.data)?;
                    } else if !s.selftest {
                        s.startup_task = read_startup_task();
                    }
                    let run = if s.selftest {
                        json!({"registered": false, "blocked": false})
                    } else {
                        read_startup_run(0)
                    };
                    let reg = run["registered"] == true;
                    let blk = run["blocked"] == true;
                    let t_en = s.startup_task["enabled"] == true;
                    Ok(json!({
                        "autostart": t_en || (reg && !blk),
                        "autostart_run_registered": reg,
                        "autostart_run_blocked": blk,
                        "autostart_task_registered": s.startup_task["registered"] == true,
                        "autostart_task_enabled": t_en,
                        "autostart_task_available": s.startup_task["available"] == true,
                    }))
                })();
                if let Some(web) = &rc.borrow().web {
                    match res {
                        Ok(data) => web.post(&json!({"type": "response", "request_id": req_id, "ok": true, "data": data})),
                        Err(e) => {
                            let denied = e.contains("0x80070005") || e.contains("Win32 5");
                            web.post(&json!({"type": "response", "request_id": req_id, "ok": false, "error": {"code": if denied { "STARTUP_ACCESS_DENIED" } else { "STARTUP_FAILED" }, "message": e}}));
                        }
                    }
                }
                return Ok(());
            }
            "ping" => {
                let mut s = rc.borrow_mut();
                s.ping_count += 1;
                s.diagnostic("Native JSON bridge ping received");
                if !s.pending_page.is_empty() {
                    let p = std::mem::take(&mut s.pending_page);
                    if let Some(web) = &s.web {
                        web.post(&json!({"type": "navigate", "page": p}));
                    }
                }
            }
            _ => {}
        }

        let (
            generation,
            hwnd,
            core,
            status_req,
            test,
            picker_test,
            zen_min,
            dir,
            test_page,
            installed,
        ) = {
            let s = rc.borrow();
            (
                s.web.as_ref().map_or(0, |w| w.generation()),
                s.window.0 as usize,
                s.core.clone(),
                kind == "get_status",
                s.selftest,
                s.picker_test && s.ready_count == 0,
                s.selftest && !s.minimize_test_done,
                s.data.to_string_lossy().into_owned(),
                s.test_page.clone(),
                s.exe_dir.join("installed.ini").exists(),
            )
        };
        let Some(core) = core else {
            return Err("Core unavailable".into());
        };
        if let Err(e) = core.request(
            request,
            Box::new(move |mut json| {
                if status_req && json["ok"] == true {
                    json["data"]["self_test"] = json!(test);
                    json["data"]["self_test_picker"] = json!(test && picker_test);
                    json["data"]["self_test_zen_minimize"] = json!(zen_min);
                    json["data"]["self_test_page"] = json!(test_page);
                    json["data"]["data_directory"] = json!(dir);
                    json["data"]["installation_mode"] =
                        json!(if installed { "installed" } else { "portable" });
                    let lang = json["data"]["config"]["language"]
                        .as_str()
                        .unwrap_or("system");
                    json["data"]["effective_language"] = json!(effective_language(lang));
                    let run = if test {
                        json!({"registered": false, "blocked": false})
                    } else {
                        read_startup_run(0)
                    };
                    let reg = run["registered"] == true;
                    let blk = run["blocked"] == true;
                    json["data"]["autostart"] = json!(reg && !blk);
                    json["data"]["autostart_run_registered"] = json!(reg);
                    json["data"]["autostart_run_blocked"] = json!(blk);
                }
                let boxed = Box::into_raw(Box::new(PostedResponse { generation, json }));
                // SAFETY: posts boxed response to UI thread via RESPONSE_MESSAGE.
                if unsafe {
                    PostMessageW(
                        Some(HWND(hwnd as *mut c_void)),
                        RESPONSE_MESSAGE,
                        WPARAM(0),
                        LPARAM(boxed as isize),
                    )
                }
                .is_err()
                {
                    // SAFETY: PostMessageW failed; reclaim boxed allocation.
                    unsafe { drop(Box::from_raw(boxed)) };
                }
            }),
        ) && let Some(web) = &rc.borrow().web
        {
            web.post(&json!({"type": "response", "request_id": req_id, "ok": false, "error": {"code": "CORE_UNAVAILABLE", "message": e}}));
        }
        Ok(())
    }

    fn on_message(rc: &Rc<RefCell<Self>>, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let (maint, legacy_maint, taskbar) = {
            let s = rc.borrow();
            (
                s.maint_message,
                legacy_maintenance_message(),
                s.taskbar_message,
            )
        };
        if m == maint || m == legacy_maint {
            rc.borrow_mut().quit();
            return LRESULT(0);
        }
        if let Some(hit) = rc.borrow_mut().caption.message(m, w.0, l.0) {
            return LRESULT(hit);
        }
        if m == WM_ACTIVATE || m == WM_SETTINGCHANGE {
            let s = rc.borrow();
            if let Some(web) = &s.web {
                let ready = web.ready();
                web.set_background(
                    if ready {
                        s.caption.background()
                    } else {
                        SPLASH_BG
                    },
                    ready && s.caption.is_glass(),
                );
                web.post(&json!({"type": "appearance", "data": s.appearance()}));
            }
        }
        if taskbar != 0 && m == taskbar {
            let mut s = rc.borrow_mut();
            if !s.exiting {
                s.tray_added = false;
                s.tray();
            }
            return LRESULT(0);
        }
        match m {
            WM_SHOWWINDOW => {
                let mut s = rc.borrow_mut();
                if w.0 == 0 {
                    s.zen_streaming = false;
                }
                if let Some(web) = &s.web {
                    // SAFETY: read-only iconic check.
                    let visible = w.0 != 0 && !unsafe { IsIconic(h) }.as_bool();
                    web.set_visible(visible);
                }
                // SAFETY: default WM_SHOWWINDOW processing.
                unsafe { DefWindowProcW(h, m, w, l) }
            }
            WM_SIZE => {
                let mut s = rc.borrow_mut();
                if !s.window.is_invalid() && w.0 as u32 != SIZE_MINIMIZED && !s.zen_fullscreen {
                    s.maximized = w.0 as u32 == SIZE_MAXIMIZED;
                }
                if w.0 as u32 == SIZE_MINIMIZED {
                    s.zen_streaming = false;
                }
                if let Some(web) = &s.web {
                    // SAFETY: read-only visibility check.
                    let vis =
                        w.0 as u32 != SIZE_MINIMIZED && unsafe { IsWindowVisible(h) }.as_bool();
                    web.set_visible(vis);
                    web.resize();
                }
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                // SAFETY: Windows passes valid MINMAXINFO pointer in lparam.
                unsafe {
                    let info = &mut *(l.0 as *mut MINMAXINFO);
                    let dpi = GetDpiForWindow(h);
                    info.ptMinTrackSize.x = mul_div(400, dpi, 96);
                    info.ptMinTrackSize.y = mul_div(400, dpi, 96);
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let s = rc.borrow();
                // SAFETY: Windows passes suggested RECT in lparam.
                unsafe {
                    let mut bounds = *(l.0 as *const RECT);
                    let mut screen = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if s.zen_fullscreen
                        && GetMonitorInfoW(
                            MonitorFromRect(&bounds, MONITOR_DEFAULTTONEAREST),
                            &mut screen,
                        )
                        .as_bool()
                    {
                        bounds = screen.rcMonitor;
                    }
                    let _ = SetWindowPos(
                        h,
                        None,
                        bounds.left,
                        bounds.top,
                        bounds.right - bounds.left,
                        bounds.bottom - bounds.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if let Some(web) = &s.web {
                    web.resize();
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let s = rc.borrow();
                let mut ps = PAINTSTRUCT::default();
                // SAFETY: standard BeginPaint/EndPaint GDI splash paint on live window.
                unsafe {
                    let dc = BeginPaint(h, &mut ps);
                    let mut r = RECT::default();
                    let _ = GetClientRect(h, &mut r);
                    let starting = s.web.as_ref().is_none_or(|w| !w.ready());
                    let bg = if starting {
                        SPLASH_BG
                    } else if s.caption.is_glass() {
                        0x0000_0000
                    } else {
                        s.caption.background()
                    };
                    let brush = CreateSolidBrush(COLORREF(bg));
                    FillRect(dc, &r, brush);
                    let _ = DeleteObject(brush.into());
                    SetBkMode(dc, TRANSPARENT);
                    if s.failure_observed && starting {
                        r.left += 24;
                        r.top += 24;
                        SetTextColor(dc, COLORREF(SPLASH_FG));
                        let mut text = wide(OsStr::new(&format!(
                            "{}\n{}",
                            ui_text("native.ui_failed"),
                            s.diagnostic
                        )));
                        text.pop();
                        DrawTextW(dc, &mut text, &mut r, DT_LEFT | DT_WORDBREAK);
                    } else if starting {
                        SetTextColor(dc, COLORREF(SPLASH_FG));
                        let dpi = GetDpiForWindow(h);
                        let font = CreateFontW(
                            -mul_div(22, dpi, 96),
                            0,
                            0,
                            0,
                            500,
                            0,
                            0,
                            0,
                            FONT_CHARSET(1),
                            FONT_OUTPUT_PRECISION(0),
                            FONT_CLIP_PRECISION(0),
                            FONT_QUALITY(4),
                            0,
                            w!("Segoe UI Variable"),
                        );
                        let prev = if !font.is_invalid() {
                            Some(SelectObject(dc, font.into()))
                        } else {
                            None
                        };
                        let mut title: Vec<u16> = "InputFlux".encode_utf16().collect();
                        DrawTextW(
                            dc,
                            &mut title,
                            &mut r,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                        if let Some(p) = prev {
                            SelectObject(dc, p);
                            let _ = DeleteObject(font.into());
                        }
                    }
                    let _ = EndPaint(h, &ps);
                }
                LRESULT(0)
            }
            TRAY_MESSAGE => {
                let ev = l.0 as u32;
                if ev == 0x0203 || ev == 0x0202 {
                    // WM_LBUTTONDBLCLK | WM_LBUTTONUP
                    rc.borrow_mut().open();
                } else if ev == 0x0205 {
                    // WM_RBUTTONUP
                    Self::menu(rc);
                }
                LRESULT(0)
            }
            RESPONSE_MESSAGE => {
                // SAFETY: reclaims PostedResponse allocated before PostMessageW.
                let mut resp = unsafe { Box::from_raw(l.0 as *mut PostedResponse) };
                let need_open_bg_campus = {
                    let mut s = rc.borrow_mut();
                    if resp.json["type"].as_str() == Some("campus_event")
                        && resp.json.get("data").is_some()
                    {
                        let event = resp.json["data"].clone();
                        let origin = s
                            .core
                            .as_ref()
                            .and_then(|c| c.command("campus_portal_context", &Value::Null).ok())
                            .and_then(|v| v["origin"].as_str().map(str::to_owned))
                            .unwrap_or_default();
                        if let Some(ev_o) = event.get("portal_origin").and_then(Value::as_str)
                            && ev_o != origin
                        {
                            return LRESULT(0);
                        }
                        s.campus_runtime_status = event["type"].as_str().unwrap_or("").to_owned();
                        s.notify_campus(&event);
                    }
                    let ok_obj = resp.json["ok"] == true && resp.json["data"].is_object();
                    if ok_obj {
                        if resp.json["data"].get("latest").is_some()
                            && resp.json["data"].get("rule").is_some()
                        {
                            resp.json["data"]["runtime_status"] = json!(s.campus_runtime_status);
                        }
                        if let Some(lang) = resp.json["data"]["language"].as_str() {
                            set_ui_language(lang);
                        }
                        if let Some(theme) = resp.json["data"]["theme"]
                            .as_str()
                            .or_else(|| resp.json["data"]["config"]["theme"].as_str())
                        {
                            s.caption.theme(theme);
                            if s.caption.consume_changed()
                                && let Some(web) = &s.web
                            {
                                let ready = web.ready();
                                web.set_background(
                                    if ready {
                                        s.caption.background()
                                    } else {
                                        SPLASH_BG
                                    },
                                    ready && s.caption.is_glass(),
                                );
                                web.post(&json!({"type": "appearance", "data": s.appearance()}));
                            }
                        }
                        if resp.json["data"].get("config").is_some() {
                            resp.json["data"]["appearance"] = s.appearance();
                            if resp.json["data"].get("autostart").is_some() {
                                let auto = resp.json["data"]["autostart"] == true
                                    || s.startup_task["enabled"] == true;
                                resp.json["data"]["autostart"] = json!(auto);
                                resp.json["data"]["autostart_task_available"] =
                                    s.startup_task["available"].clone();
                                resp.json["data"]["autostart_task_registered"] =
                                    s.startup_task["registered"].clone();
                                resp.json["data"]["autostart_task_enabled"] =
                                    s.startup_task["enabled"].clone();
                            }
                        }
                    }
                    let mut bg_campus = false;
                    if ok_obj && resp.json["data"].get("campus_enabled").is_some() {
                        let ctx = s
                            .core
                            .as_ref()
                            .and_then(|c| c.command("campus_portal_context", &Value::Null).ok())
                            .unwrap_or_else(|| json!({}));
                        if let Some(portal) = &s.portal {
                            if !portal.matches_scope(&ctx) {
                                portal.close();
                                s.portal = None;
                                s.campus_runtime_status.clear();
                            } else {
                                portal.set_refresh(
                                    ctx["refresh_minutes"].as_u64().unwrap_or(5) as u32
                                );
                                portal.update_rule(ctx["rule"].clone());
                            }
                        } else if resp.json["data"]["campus_enabled"] == true
                            && !ctx["rule"].is_null()
                        {
                            bg_campus = true;
                        }
                    }
                    if ok_obj
                        && resp.json["data"]["deleted"] == true
                        && let Some(portal) = &s.portal
                    {
                        portal.update_rule(Value::Null);
                    }
                    if let Some(web) = &s.web
                        && resp.generation == web.generation()
                    {
                        web.post(&resp.json);
                    }
                    bg_campus
                };
                if need_open_bg_campus && let Err(e) = Self::open_campus(rc, true) {
                    Self::campus_event(rc, json!({"type": "campus_error", "message": e}));
                }
                LRESULT(0)
            }
            msg if msg == WM_APP + 30 => {
                let mut s = rc.borrow_mut();
                s.zen_streaming = false;
                if s.zen_fullscreen {
                    s.set_zen_fullscreen(false);
                }
                if let Some(web) = &s.web {
                    web.close();
                }
                // SAFETY: read-only visibility check.
                if unsafe { IsWindowVisible(h) }.as_bool() && s.recoveries < 3 {
                    s.recoveries += 1;
                    s.pending_open = true;
                } else {
                    s.diagnostic(
                        "Repeated WebView2 failures; automatic retries stopped. Use tray to retry manually.",
                    );
                }
                LRESULT(0)
            }
            msg if msg == WM_APP + 51 => {
                rc.borrow_mut().open();
                LRESULT(0)
            }
            msg if msg == WM_APP + 52 => {
                let mut s = rc.borrow_mut();
                if let Some(handle) = s.exit_thread.take() {
                    let _ = handle.join();
                }
                if w.0 == 1 {
                    if s.selftest {
                        if let Some(c) = &s.core {
                            c.cancel_stop();
                        }
                        s.diagnostic("SELFTEST FAIL: exit persistence preparation failed");
                        if let Some(c) = &s.core {
                            c.stop();
                        }
                    } else if !s.ending_session.load(Ordering::SeqCst) {
                        let w_msg = wide(OsStr::new(ui_text("native.save_prompt")));
                        let w_title = wide(OsStr::new(ui_text("native.save_failed")));
                        // SAFETY: modal save-failure confirmation dialog.
                        let res = unsafe {
                            MessageBoxW(
                                Some(s.window),
                                PCWSTR(w_msg.as_ptr()),
                                PCWSTR(w_title.as_ptr()),
                                MB_OKCANCEL | MB_ICONERROR,
                            )
                        };
                        if res != IDOK {
                            if let Some(c) = &s.core {
                                c.cancel_stop();
                            }
                            s.exiting = false;
                            s.diagnostic(
                                "Exit cancelled; monitoring core retained for automatic persistence recovery",
                            );
                            return LRESULT(0);
                        }
                        let core = s.core.clone();
                        let hwnd = s.window.0 as usize;
                        s.exit_thread = Some(thread::spawn(move || {
                            if let Some(c) = core {
                                c.stop();
                            }
                            // SAFETY: signals final shutdown completion.
                            unsafe {
                                let _ = PostMessageW(
                                    Some(HWND(hwnd as *mut c_void)),
                                    WM_APP + 52,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }));
                        return LRESULT(0);
                    }
                }
                if let Some(web) = &s.web {
                    web.close();
                }
                s.finalizing = true;
                s.final_tick = tick64();
                s.diagnostic(
                    "Core stopped and SQLite closed; awaiting WebView2 process-group exit",
                );
                LRESULT(0)
            }
            WM_TIMER => {
                Self::on_timer(rc);
                LRESULT(0)
            }
            WM_QUERYENDSESSION => {
                let mut s = rc.borrow_mut();
                let msg = if (l.0 as u32 & 0x8000_0000) != 0 {
                    "Windows logoff requested; scheduling checkpoint"
                } else {
                    "Windows shutdown/restart requested; scheduling checkpoint"
                };
                s.diagnostic(msg);
                if let Some(c) = &s.core {
                    c.notify(8, 0, 0, 0);
                }
                LRESULT(1)
            }
            WM_ENDSESSION => {
                let mut s = rc.borrow_mut();
                if w.0 != 0 {
                    s.ending_session.store(true, Ordering::SeqCst);
                    if let Some(c) = &s.core {
                        let _ = c.command("flush_now", &json!({"timeout_ms": 1500}));
                    }
                    s.quit();
                } else if let Some(c) = &s.core {
                    c.cancel_stop();
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let close_to_tray = rc.borrow().core_status()["config"]["close_to_tray"]
                    .as_bool()
                    .unwrap_or(true);
                if close_to_tray {
                    rc.borrow_mut().hide();
                } else {
                    rc.borrow_mut().quit();
                }
                LRESULT(0)
            }
            WM_EXITSIZEMOVE => {
                rc.borrow().save_window();
                LRESULT(0)
            }
            WM_DESTROY => {
                // SAFETY: cleans up main timer and exits message loop.
                unsafe {
                    let _ = KillTimer(Some(h), 1);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            // SAFETY: default window procedure.
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        }
    }

    fn on_timer(rc: &Rc<RefCell<Self>>) {
        let mut s = rc.borrow_mut();
        if let Some(web) = &s.web {
            web.release_closed_environment();
        }
        if s.finalizing {
            let closing = s.web.as_ref().is_some_and(|w| w.closing());
            if !closing || tick64().saturating_sub(s.final_tick) > 30_000 {
                if closing {
                    s.shutdown_verified = false;
                    s.diagnostic("WebView2 shutdown exceeded 30s; process release not verified");
                } else {
                    s.diagnostic("WebView2 released; core stopped; SQLite closed; tray removed");
                }
                if s.tray_added {
                    // SAFETY: removes registered tray icon before window destruction.
                    unsafe {
                        let _ = Shell_NotifyIconW(NIM_DELETE, &s.nid);
                    }
                    s.tray_added = false;
                }
                let hwnd = s.window;
                drop(s);
                // SAFETY: destroys owned main window.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            return;
        }
        if s.exiting {
            return;
        }
        s.publish_zen_sample();
        if !s.tray_added && tick64().saturating_sub(s.last_tray_attempt) >= 5000 {
            s.tray();
        }
        if s.background_tray_pending && tick64().saturating_sub(s.start_tick) >= 30_000 {
            s.background_tray_pending = false;
            s.diagnostic("Background startup: tray unavailable; opening the main window");
            s.open();
        }
        let status = s.core_status();
        let lang = status["config"]["language"].as_str().unwrap_or("system");
        let theme = status["config"]["theme"].as_str().unwrap_or("glass");
        set_ui_language(lang);
        s.caption.theme(theme);
        if s.caption.consume_changed()
            && let Some(web) = &s.web
        {
            let ready = web.ready();
            web.set_background(
                if ready {
                    s.caption.background()
                } else {
                    SPLASH_BG
                },
                ready && s.caption.is_glass(),
            );
            web.post(&json!({"type": "appearance", "data": s.appearance()}));
        }
        if s.core_seconds > 0
            && tick64().saturating_sub(s.start_tick) >= (s.core_seconds as u64) * 1000
        {
            s.diagnostic("Core-only timed run completed");
            s.quit();
            return;
        }
        if s.tray_added {
            let key = if status["session_locked"] == true {
                "tray.locked"
            } else if status["monitoring"] == true {
                "tray.active"
            } else {
                "tray.paused"
            };
            let label = ui_text(key);
            if s.last_tray_state != label {
                s.last_tray_state = label.to_owned();
                copy_wide_trunc(&mut s.nid.szTip, label);
                s.nid.uFlags = NIF_TIP;
                // SAFETY: updates tray tooltip on live icon.
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &s.nid);
                }
            }
        }
        if s.pending_open && s.web.as_ref().is_none_or(|w| !w.closing()) {
            s.open();
        }
        if !s.selftest {
            return;
        }
        let now = tick64();
        if s.expect_failure && s.failure_observed {
            s.diagnostic("EXPECTED UI FAILURE safely handled; stopping core");
            s.quit();
            return;
        }
        let web_ready = s.web.as_ref().is_some_and(|w| w.ready());
        if web_ready && s.self_stage == 0 && s.ping_count >= (s.ready_count + 1) * 2 {
            if !s.minimize_test_done {
                s.minimize_test_done = true;
                s.self_stage = 2;
                s.stage_tick = now;
                let hwnd = s.window;
                drop(s);
                // SAFETY: minimizes self-test window.
                unsafe {
                    SendMessageW(
                        hwnd,
                        WM_SYSCOMMAND,
                        Some(WPARAM(SC_MINIMIZE as usize)),
                        Some(LPARAM(0)),
                    );
                }
                return;
            }
            if s.crash_test && !s.crash_done {
                s.crash_done = true;
                s.ping_count = 0;
                let ok = s.web.as_ref().is_some_and(|w| w.crash_browser_for_test());
                s.diagnostic(if ok {
                    "Selftest: terminated only this test WebView2 browser PID"
                } else {
                    "Selftest browser fault injection failed"
                });
                return;
            }
            if !s.preview_started {
                // SAFETY: checks native resize border hit-test when not maximized.
                let ok = unsafe {
                    if !IsZoomed(s.window).as_bool() {
                        let (mut outer, mut client) = (RECT::default(), RECT::default());
                        let mut origin = POINT::default();
                        let _ = GetWindowRect(s.window, &mut outer);
                        let _ = GetClientRect(s.window, &mut client);
                        let _ = ClientToScreen(s.window, &mut origin);
                        let hit = SendMessageW(
                            s.window,
                            WM_NCHITTEST,
                            Some(WPARAM(0)),
                            Some(make_lparam(outer.right - 2, origin.y + client.bottom / 2)),
                        )
                        .0;
                        hit == HTRIGHT as isize
                    } else {
                        true
                    }
                };
                if !ok {
                    s.diagnostic("SELFTEST FAIL: Native resize edge hit-test failed");
                    s.quit();
                    return;
                }
                s.diagnostic(
                    "System resize frame hit-test passed; native non-client area retained",
                );
                s.preview_started = true;
                let file = s
                    .data
                    .join("logs")
                    .join(format!("selftest-{}.png", s.test_page));
                let weak = Rc::downgrade(rc);
                if let Some(web) = &s.web {
                    web.capture_preview(
                        &file,
                        Box::new(move |ok| {
                            if let Some(app) = weak.upgrade() {
                                let mut st = app.borrow_mut();
                                st.preview_ok = ok;
                                st.preview_done = true;
                                st.diagnostic(if ok {
                                    "Selftest WebView2 PNG capture succeeded"
                                } else {
                                    "Selftest WebView2 PNG capture failed"
                                });
                            }
                        }),
                    );
                }
                return;
            }
            if !s.preview_done {
                return;
            }
            if s.preview_ok && !s.frame_captured {
                s.frame_captured = true;
                let page_png = s
                    .data
                    .join("logs")
                    .join(format!("selftest-{}.png", s.test_page));
                let win_png = s
                    .data
                    .join("logs")
                    .join(format!("selftest-window-{}.png", s.test_page));
                let captured = s.caption.capture_frame(&page_png, &win_png);
                s.preview_ok = captured;
                s.diagnostic(if captured {
                    "Native caption + WebView preview image saved"
                } else {
                    "SELFTEST FAIL: native frame image capture failed"
                });
                let diag = s.caption.state()["diagnostic"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                s.diagnostic(&diag);
            }
            s.ready_count += 1;
            if s.ready_count >= s.cycles {
                let png_ok = fs::read(&s.test_summary_png)
                    .is_ok_and(|b| b.len() >= 8 && &b[..8] == b"\x89PNG\r\n\x1a\n");
                if !png_ok {
                    s.preview_ok = false;
                    s.diagnostic("SELFTEST FAIL: summary PNG download missing or invalid");
                    s.quit();
                    return;
                }
                let rc_n = s.ready_count;
                s.diagnostic(&format!(
                    "SELFTEST PASS: pages, JSON bridge, repeated close/browser exit/reopen cycles={rc_n}"
                ));
                s.quit();
                return;
            }
            let close_to_tray = status["config"]["close_to_tray"].as_bool().unwrap_or(true);
            if close_to_tray {
                if !s.tray_recovery_checked {
                    s.tray_recovery_checked = true;
                    // SAFETY: tests actual missing-icon recovery and idempotent registration.
                    unsafe {
                        let _ = Shell_NotifyIconW(NIM_DELETE, &s.nid);
                    }
                    s.tray_added = false;
                    s.tray();
                    s.tray();
                    if !s.tray_added {
                        s.diagnostic("SELFTEST FAIL: Tray recovery unavailable");
                        s.quit();
                        return;
                    }
                    s.diagnostic("Tray registration recovered after own icon removal; duplicate registration preserved it");
                }
                let hwnd = s.window;
                drop(s);
                // SAFETY: tests caption close hiding to tray.
                unsafe {
                    SendMessageW(
                        hwnd,
                        WM_SYSCOMMAND,
                        Some(WPARAM(SC_CLOSE as usize)),
                        Some(LPARAM(0)),
                    );
                }
                let mut s = rc.borrow_mut();
                // SAFETY: verifies window is hidden.
                if unsafe { IsWindowVisible(hwnd) }.as_bool() {
                    s.diagnostic("SELFTEST FAIL: Caption close did not hide to tray");
                    s.quit();
                    return;
                }
                s.diagnostic("Caption close button: hidden to tray; monitoring core retained");
                s.self_stage = 1;
                s.stage_tick = now;
                return;
            } else {
                s.hide();
                s.self_stage = 1;
                s.stage_tick = now;
                return;
            }
        } else if s.self_stage == 2 {
            if !s.hidden_check_started && now.saturating_sub(s.stage_tick) > 250 {
                s.hidden_check_started = true;
                let zen = !s.zen_minimize_request.is_null();
                let weak = Rc::downgrade(rc);
                if let Some(web) = &s.web {
                    web.verify_hidden_ui(
                        Box::new(move |ok| {
                            if let Some(app) = weak.upgrade() {
                                let mut st = app.borrow_mut();
                                let hidden_ok = ok && (!zen || !st.zen_streaming);
                                st.hidden_ui_ok = hidden_ok;
                                st.hidden_check_done = true;
                                st.diagnostic(if hidden_ok {
                                    if zen {
                                        "Minimized Pulse mode: stream and frames stopped; canvas released"
                                    } else {
                                        "Minimized UI: native visibility false and refresh timer stopped"
                                    }
                                } else {
                                    "SELFTEST FAIL: minimized UI work did not stop"
                                });
                            }
                        }),
                        zen,
                    );
                }
            }
            if s.hidden_check_done && now.saturating_sub(s.stage_tick) > 1000 {
                if !s.hidden_ui_ok {
                    s.quit();
                    return;
                }
                let hwnd = s.window;
                let zreq = s.zen_minimize_request.take();
                s.self_stage = 0;
                drop(s);
                // SAFETY: restores minimized self-test window.
                unsafe {
                    SendMessageW(
                        hwnd,
                        WM_SYSCOMMAND,
                        Some(WPARAM(SC_RESTORE as usize)),
                        Some(LPARAM(0)),
                    );
                }
                if !zreq.is_null()
                    && let Some(web) = &rc.borrow().web
                {
                    web.post(&json!({"type": "response", "request_id": zreq, "ok": true}));
                }
                return;
            } else if now.saturating_sub(s.stage_tick) > 5000 {
                s.diagnostic("SELFTEST FAIL: hidden UI verification timed out");
                s.quit();
                return;
            }
        } else if s.self_stage == 1
            && now.saturating_sub(s.stage_tick) > 1500
            && s.web.as_ref().is_none_or(|w| !w.closing())
        {
            let hb = status["heartbeat_ms"].as_i64().unwrap_or(0);
            s.diagnostic(&format!("Selftest: core heartbeat while UI closed={hb}"));
            s.open();
            s.self_stage = 0;
        }
        let budget = (s.cycles as u64) * 20_000 + 30_000 + if s.picker_test { 90_000 } else { 0 };
        if now.saturating_sub(s.start_tick) > budget {
            s.diagnostic("SELFTEST FAIL: timeout");
            s.quit();
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(h) = self.exit_thread.take() {
            let _ = h.join();
        }
        if let Some(c) = self.cloud.take() {
            c.stop();
        }
        if let Some(c) = self.core.take() {
            c.stop();
        }
        if let Some(p) = self.portal.take() {
            p.close();
        }
        if self.tray_added {
            // SAFETY: removes registered tray icon on drop.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
            }
        }
        if !self.instance_mutex.is_invalid() {
            // SAFETY: closes owned mutex handle.
            unsafe {
                let _ = CloseHandle(self.instance_mutex);
            }
        }
        if !self.data_lock.is_invalid() {
            // SAFETY: closes owned lock file handle.
            unsafe {
                let _ = CloseHandle(self.data_lock);
            }
        }
    }
}

unsafe extern "system" fn main_wnd_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCCREATE {
        // SAFETY: CREATESTRUCTW is valid during WM_NCCREATE.
        let cs = unsafe { &*(l.0 as *const CREATESTRUCTW) };
        // SAFETY: stores raw pointer to Rc<RefCell<App>> (lives across message loop).
        unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize) };
        // SAFETY: default NCCREATE handling.
        return unsafe { DefWindowProcW(h, m, w, l) };
    }
    // SAFETY: reads stored Rc<RefCell<App>> pointer.
    let ptr = unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as *const Rc<RefCell<App>>;
    if ptr.is_null() {
        // SAFETY: default window procedure before/after attachment.
        return unsafe { DefWindowProcW(h, m, w, l) };
    }
    // SAFETY: Rc<RefCell<App>> lives on run_app stack until after DestroyWindow.
    let rc = unsafe { &*ptr }.clone();
    if rc.try_borrow_mut().is_err() {
        // SAFETY: reentrant Win32 dispatch while App state is mutably borrowed;
        // defer to default window procedure instead of panicking.
        return unsafe { DefWindowProcW(h, m, w, l) };
    }
    App::on_message(&rc, h, m, w, l)
}

fn parse_args() -> Result<Options, i32> {
    let args: Vec<String> = std::env::args().collect();
    let mut opt = Options {
        cycles: 2,
        page: "dashboard".into(),
        ..Default::default()
    };
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--self-test" => opt.selftest = true,
            "--self-test-picker" => {
                opt.selftest = true;
                opt.picker_test = true;
            }
            "--background" => opt.background = true,
            "--data-dir" if i + 1 < args.len() => {
                i += 1;
                opt.data = PathBuf::from(&args[i]);
            }
            "--cycles" if i + 1 < args.len() => {
                i += 1;
                opt.cycles = args[i].parse::<i32>().unwrap_or(2).clamp(2, 100);
            }
            "--core-seconds" if i + 1 < args.len() => {
                i += 1;
                opt.core_seconds = args[i].parse::<i32>().unwrap_or(1).clamp(1, 86400);
                opt.background = true;
            }
            "--self-test-size" if i + 1 < args.len() => {
                i += 1;
                if let Some((w, h)) = args[i].split_once('x') {
                    opt.test_width = w.parse::<i32>().unwrap_or(0).clamp(320, 3840);
                    opt.test_height = h.parse::<i32>().unwrap_or(0).clamp(300, 2160);
                }
            }
            "--self-test-page" if i + 1 < args.len() => {
                i += 1;
                opt.page = args[i].clone();
            }
            "--expect-ui-failure" => opt.expect_failure = true,
            "--self-test-crash" => opt.crash_test = true,
            "--self-test-early-close" => opt.early_close = true,
            _ => {}
        }
        i += 1;
    }
    if ![
        "dashboard",
        "keyboard",
        "mouse",
        "network",
        "history",
        "settings",
        "usage",
        "music",
    ]
    .contains(&opt.page.as_str())
    {
        return Err(2);
    }
    Ok(opt)
}

fn run_app(instance: HINSTANCE, options: &Options) -> Result<i32, (&'static str, String)> {
    let rc = Rc::new(RefCell::new(App::new(instance, options)));
    let mut stage = "Executable path";
    let mut exe_buf = vec![0u16; 32768];
    // SAFETY: queries current executable full path.
    let len = unsafe { GetModuleFileNameW(None, &mut exe_buf) } as usize;
    if len == 0 || len >= exe_buf.len() {
        return Err((stage, "Cannot resolve executable path".into()));
    }
    let exe_file = PathBuf::from(OsString::from_wide(&exe_buf[..len]));
    let exe_dir = exe_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    stage = "Data directory";
    let mut data = resolve_data_dir(&exe_dir, &options.data).map_err(|e| (stage, e))?;
    let writable = fs::create_dir_all(data.join("logs"))
        .and_then(|_| fs::write(data.join("logs").join("write-test.tmp"), b"writable"));
    if let Err(err) = writable {
        if options.selftest || options.background {
            return Err((stage, err.to_string()));
        }
        if exe_dir.join("installed.ini").exists() {
            return Err((
                stage,
                "Installed data directory is not writable. Repair permissions or choose another installation directory. Data is preserved.".into(),
            ));
        }
        let w_msg = wide(OsStr::new(ui_text("native.data_prompt")));
        let w_title = wide(OsStr::new(ui_text("native.data_title")));
        // SAFETY: prompts user to choose a writable data folder.
        let ans = unsafe {
            MessageBoxW(
                None,
                PCWSTR(w_msg.as_ptr()),
                PCWSTR(w_title.as_ptr()),
                MB_YESNO | MB_ICONWARNING,
            )
        };
        if ans != IDYES {
            return Err((stage, "No writable data directory selected".into()));
        }
        // SAFETY: standard FileOpenDialog folder picker on STA thread.
        let picked = unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|_| (stage, "Cannot open folder picker".to_owned()))?;
            let _ = dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
            dialog
                .Show(None)
                .map_err(|_| (stage, "Data selection cancelled".to_owned()))?;
            let item = dialog
                .GetResult()
                .map_err(|_| (stage, "Cannot read selected directory".to_owned()))?;
            let pw = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|_| (stage, "Cannot resolve selected directory".to_owned()))?;
            let p = PathBuf::from(pw.to_string().unwrap_or_default());
            CoTaskMemFree(Some(pw.0.cast()));
            p
        };
        data = picked;
        fs::create_dir_all(data.join("logs")).map_err(|e| (stage, e.to_string()))?;
    }

    stage = "Data lock";
    let mut hash = 1469598103934665603u64;
    let canon = strip_verbatim(fs::canonicalize(&data).unwrap_or_else(|_| data.clone()));
    for c in canon.as_os_str().encode_wide() {
        let lower = if (b'A' as u16..=b'Z' as u16).contains(&c) {
            c + 32
        } else {
            c
        };
        hash ^= lower as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    let mutex_name = wide(OsStr::new(&format!("Local\\InputFlux-{hash}")));
    // SAFETY: creates named single-instance mutex.
    let mutex = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) }
        .map_err(|_| (stage, "Cannot create single-instance lock".to_owned()))?;
    // SAFETY: checks ERROR_ALREADY_EXISTS right after CreateMutexW.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: closes duplicate mutex handle.
        unsafe {
            let _ = CloseHandle(mutex);
        }
        if !options.background {
            // SAFETY: wakes existing InputFlux desktop window.
            if let Ok(existing) = unsafe { FindWindowW(w!("InputFlux.Desktop"), PCWSTR::null()) }
                && !existing.is_invalid()
            {
                // SAFETY: posts wake message to existing InputFlux window.
                unsafe {
                    let _ = PostMessageW(Some(existing), WM_APP + 51, WPARAM(0), LPARAM(0));
                }
            }
        }
        return Ok(0);
    }
    let lock_file = wide(data.join("data.lock").as_os_str());
    // SAFETY: acquires exclusive writer lock on data.lock.
    let data_lock = unsafe {
        CreateFileW(
            PCWSTR(lock_file.as_ptr()),
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_READ,
            None,
            OPEN_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|_| {
        // SAFETY: releases mutex on lock failure.
        unsafe {
            let _ = CloseHandle(mutex);
        }
        (
            stage,
            "PulseTrace data directory is already in use or cannot be locked; existing data preserved"
                .to_owned(),
        )
    })?;

    stage = "Desktop log";
    let logfile = data.join("logs").join("desktop.log");
    if fs::metadata(&logfile).is_ok_and(|m| m.len() > 1024 * 1024) {
        let _ = fs::rename(&logfile, data.join("logs").join("desktop.previous.log"));
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&logfile)
        .map_err(|_| {
            (
                stage,
                "Application data directory is not writable".to_owned(),
            )
        })?;

    {
        let mut s = rc.borrow_mut();
        s.exe_file = exe_file.clone();
        s.exe_dir = exe_dir.clone();
        s.data = data.clone();
        s.instance_mutex = mutex;
        s.data_lock = data_lock;
        s.log_path = logfile.clone();
    }
    let panic_log = logfile;
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&panic_log)
        {
            let _ = writeln!(f, "{} PANIC: {info}", raw_input_native::utc());
        }
    }));

    stage = "Statistics and settings";
    if !options.selftest {
        let _ = cloud_archive::apply(&data, || Ok(()));
    }
    let core =
        Arc::new(core_service::Service::new(data.clone(), APP_VERSION).map_err(|e| (stage, e))?);
    let initial_cfg = core
        .command("status", &Value::Null)
        .map_err(|e| (stage, e))?["config"]
        .clone();
    set_ui_language(initial_cfg["language"].as_str().unwrap_or("system"));
    core.start().map_err(|e| (stage, e))?;

    let cloud = Arc::new(cloud_service::Service::new(
        data.clone(),
        APP_VERSION.into(),
        cloud_service::Foreign {
            context: Arc::as_ptr(&core) as usize,
            callback: cloud_snapshot_callback,
        },
        !options.selftest,
        true,
    ));
    let updates =
        update_service::Service::new(data.clone(), APP_VERSION.into(), Vec::new(), true, None);
    if !options.selftest && initial_cfg["check_updates_on_start"] == true {
        let _ = updates.command(
            "check",
            &json!({
                "channel": initial_cfg["update_channel"].as_str().unwrap_or("stable"),
                "source": initial_cfg["update_source"].as_str().unwrap_or("auto"),
            }),
        );
    }
    {
        let mut s = rc.borrow_mut();
        s.core = Some(core.clone());
        s.cloud = Some(cloud);
        s.updates = Some(updates);
    }

    stage = "Application window";
    // SAFETY: loads standard arrow cursor.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    // SAFETY: loads app icon resource 101.
    let icon = unsafe { LoadIconW(Some(instance), PCWSTR(IDI_PULSETRACE as *const u16)) }
        .unwrap_or_default();
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(main_wnd_proc),
        hInstance: instance,
        hCursor: cursor,
        hIcon: icon,
        lpszClassName: w!("InputFlux.Desktop"),
        ..Default::default()
    };
    // SAFETY: registers main window class.
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err((stage, "RegisterClass failed".into()));
    }

    let (mut x, mut y, mut width, mut height) = (CW_USEDEFAULT, CW_USEDEFAULT, 1180, 820);
    if let Ok(raw) = fs::read_to_string(data.join("window.json"))
        && let Ok(p) = serde_json::from_str::<Value>(&raw)
    {
        rc.borrow_mut().maximized = p["maximized"] == true;
        let mut work = RECT::default();
        // SAFETY: queries desktop work area.
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast()),
                Default::default(),
            );
        }
        let max_w = (work.right - work.left).max(800);
        let max_h = (work.bottom - work.top).max(600);
        width = (p["width"].as_i64().unwrap_or(1180) as i32).clamp(800, max_w);
        height = (p["height"].as_i64().unwrap_or(820) as i32).clamp(600, max_h);
        x = (p["left"].as_i64().unwrap_or(work.left as i64) as i32)
            .clamp(work.left, (work.right - width).max(work.left));
        y = (p["top"].as_i64().unwrap_or(work.top as i64) as i32)
            .clamp(work.top, (work.bottom - height).max(work.top));
    }
    if options.selftest && options.test_width > 0 && options.test_height > 0 {
        // SAFETY: adjusts self-test client dimensions for current system DPI.
        unsafe {
            let dpi = GetDpiForSystem();
            let mut client = RECT {
                left: 0,
                top: 0,
                right: mul_div(options.test_width, dpi, 96),
                bottom: mul_div(options.test_height, dpi, 96),
            };
            let _ = AdjustWindowRectExForDpi(
                &mut client,
                WS_OVERLAPPEDWINDOW,
                false,
                WINDOW_EX_STYLE(0),
                dpi,
            );
            width = client.right - client.left;
            height = client.bottom - client.top;
        }
        rc.borrow_mut().maximized = false;
    }

    // SAFETY: `rc` remains alive on this stack frame until after message loop & DestroyWindow.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("InputFlux.Desktop"),
            w!("InputFlux"),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance),
            Some((&rc as *const Rc<RefCell<App>>).cast()),
        )
    }
    .map_err(|_| (stage, "CreateWindow failed".to_owned()))?;

    {
        let mut s = rc.borrow_mut();
        s.window = window;
        s.caption.create(window.0 as usize);
        s.caption
            .theme(initial_cfg["theme"].as_str().unwrap_or("glass"));
    }

    if options.selftest {
        // SAFETY: runs native non-client caption drag/maximize/restore/minimize checks.
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let (px, py) = caption_point_for(window);
            if SendMessageW(
                window,
                WM_NCHITTEST,
                Some(WPARAM(0)),
                Some(make_lparam(px, py)),
            )
            .0 != HTCAPTION as isize
            {
                return Err((stage, "Caption drag hit-test failed".into()));
            }
            let (mx, my) = maximize_point_for(window);
            let mhit = SendMessageW(
                window,
                WM_NCHITTEST,
                Some(WPARAM(0)),
                Some(make_lparam(mx, my)),
            )
            .0;
            rc.borrow_mut()
                .diagnostic(&format!("Native maximize point={mx},{my} hit={mhit}"));
            if mhit != HTMAXBUTTON as isize {
                return Err((
                    stage,
                    "Native maximize hit-test did not return HTMAXBUTTON".into(),
                ));
            }
            rc.borrow_mut()
                .diagnostic("Native HTMAXBUTTON verified; system Snap Layout handling retained");
            SendMessageW(
                window,
                WM_SYSCOMMAND,
                Some(WPARAM(SC_MAXIMIZE as usize)),
                Some(LPARAM(0)),
            );
            if !IsZoomed(window).as_bool() {
                return Err((stage, "Caption maximize failed".into()));
            }
            SendMessageW(
                window,
                WM_SYSCOMMAND,
                Some(WPARAM(SC_RESTORE as usize)),
                Some(LPARAM(0)),
            );
            if IsZoomed(window).as_bool() {
                return Err((stage, "Caption restore failed".into()));
            }
            SendMessageW(
                window,
                WM_NCLBUTTONDBLCLK,
                Some(WPARAM(HTCAPTION as usize)),
                Some(make_lparam(px, py)),
            );
            if !IsZoomed(window).as_bool() {
                return Err((stage, "Native caption double-click failed".into()));
            }
            SendMessageW(
                window,
                WM_SYSCOMMAND,
                Some(WPARAM(SC_RESTORE as usize)),
                Some(LPARAM(0)),
            );
            SendMessageW(
                window,
                WM_SYSCOMMAND,
                Some(WPARAM(SC_MINIMIZE as usize)),
                Some(LPARAM(0)),
            );
            if !IsIconic(window).as_bool() {
                return Err((stage, "Caption minimize failed".into()));
            }
            SendMessageW(
                window,
                WM_SYSCOMMAND,
                Some(WPARAM(SC_RESTORE as usize)),
                Some(LPARAM(0)),
            );
            rc.borrow_mut()
                .diagnostic("Caption native minimize/maximize/restore and drag hit-test passed");
        }
    }

    // SAFETY: assigns DPI-appropriate window icons and logs client pixel dimensions.
    unsafe {
        let dpi = GetDpiForWindow(window);
        for kind in [ICON_SMALL, ICON_BIG] {
            let sz = GetSystemMetricsForDpi(
                if kind == ICON_SMALL {
                    SM_CXSMICON
                } else {
                    SM_CXICON
                },
                dpi,
            );
            let hicon = LoadImageW(
                Some(instance),
                PCWSTR(IDI_PULSETRACE as *const u16),
                IMAGE_ICON,
                sz,
                sz,
                LR_SHARED,
            )
            .map_err(|_| {
                (
                    stage,
                    "PulseTrace application icon resource missing".to_owned(),
                )
            })?;
            SendMessageW(
                window,
                0x0080, // WM_SETICON
                Some(WPARAM(kind as usize)),
                Some(LPARAM(hicon.0 as isize)),
            );
        }
        let mut bounds = RECT::default();
        let _ = GetClientRect(window, &mut bounds);
        rc.borrow_mut().diagnostic(&format!(
            "Window client pixels={}x{}; DPI={}; custom window/tray icon resource=101",
            bounds.right, bounds.bottom, dpi
        ));
    }

    if options.selftest {
        // SAFETY: current process ID.
        let pid = unsafe { GetCurrentProcessId() };
        rc.borrow_mut().test_summary_png = data
            .join("logs")
            .join(format!("selftest-summary-{pid}.png"));
    }

    let weak_cmd = Rc::downgrade(&rc);
    let weak_diag = Rc::downgrade(&rc);
    let web = WebViewHost::new(
        window,
        data.clone(),
        exe_dir.join("web"),
        Rc::new(move |req| {
            if let Some(app) = weak_cmd.upgrade() {
                let req_id = req.get("request_id").cloned().unwrap_or(Value::Null);
                if let Err(e) = App::command(&app, req)
                    && let Some(w) = &app.borrow().web
                {
                    w.post(&json!({"type": "response", "request_id": req_id, "ok": false, "error": {"code": "COMMAND_FAILED", "message": e}}));
                }
            }
        }),
        Rc::new(move |msg| {
            if let Some(app) = weak_diag.upgrade() {
                app.borrow_mut().diagnostic(&msg);
            }
        }),
    );
    let initial_glass = rc.borrow().caption.is_glass();
    web.set_background(SPLASH_BG, initial_glass);
    {
        let mut s = rc.borrow_mut();
        s.web = Some(web);
        // SAFETY: registers Explorer TaskbarCreated notification.
        s.taskbar_message = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        s.tray();
    }

    if !options.selftest
        && let Ok(ctx) = core.command("campus_portal_context", &Value::Null)
        && ctx["enabled"] == true
        && !ctx["rule"].is_null()
        && let Err(e) = App::open_campus(&rc, true)
    {
        rc.borrow_mut()
            .diagnostic(&format!("Campus background restore failed: {e}"));
    }

    if !options.selftest && options.data.as_os_str().is_empty() && options.core_seconds == 0 {
        match calibrate_startup_run(&exe_file, 0) {
            Ok(true) => rc
                .borrow_mut()
                .diagnostic("Updated moved PulseTrace startup path"),
            Ok(false) => {}
            Err(_) => rc
                .borrow_mut()
                .diagnostic("Cannot update moved PulseTrace startup path"),
        }
        rc.borrow_mut().startup_task = read_startup_task();
    }

    // SAFETY: starts main 1s (250ms in self-test) periodic timer.
    unsafe {
        let _ = SetTimer(
            Some(window),
            1,
            if options.selftest { 250 } else { 1000 },
            None,
        );
    }
    if !options.background {
        rc.borrow_mut().open();
    }
    if options.early_close {
        let mut s = rc.borrow_mut();
        s.hide();
        s.pending_open = true;
    }

    let mut msg = MSG::default();
    // SAFETY: standard Win32 message loop on UI STA thread.
    let loop_rc = unsafe {
        let rc_loop = loop {
            let r = GetMessageW(&mut msg, None, 0, 0).0;
            if r <= 0 {
                break r;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        };
        while PeekMessageW(
            &mut msg,
            None,
            RESPONSE_MESSAGE,
            RESPONSE_MESSAGE,
            PM_REMOVE,
        )
        .as_bool()
        {
            drop(Box::from_raw(msg.lParam.0 as *mut PostedResponse));
        }
        let _ = UnregisterClassW(w!("InputFlux.Desktop"), Some(instance));
        rc_loop
    };

    let (shutdown_ok, expect_fail, fail_obs, ready_n, ping_n, prev_ok) = {
        let mut s = rc.borrow_mut();
        if let Some(h) = s.exit_thread.take() {
            let _ = h.join();
        }
        if let Some(c) = s.core.take() {
            c.stop();
        }
        s.web = None;
        (
            s.shutdown_verified,
            s.expect_failure,
            s.failure_observed,
            s.ready_count,
            s.ping_count,
            s.preview_ok,
        )
    };
    if !shutdown_ok {
        return Ok(3);
    }
    if expect_fail {
        return Ok(if fail_obs { 0 } else { 2 });
    }
    if options.selftest {
        Ok(
            if ready_n == options.cycles && ping_n >= options.cycles * 2 && prev_ok {
                0
            } else {
                2
            },
        )
    } else {
        Ok(if loop_rc == -1 { 1 } else { 0 })
    }
}

pub fn run_desktop() -> i32 {
    init_language();
    // SAFETY: initializes STA COM and PerMonitorV2 DPI awareness for process lifetime.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if com.is_err() {
        write_startup_error("COM initialization", com.0 as u32);
        return 1;
    }
    // SAFETY: process-level PerMonitorV2 DPI awareness.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let options = match parse_args() {
        Ok(o) => o,
        Err(code) => {
            // SAFETY: paired with CoInitializeEx above.
            unsafe { CoUninitialize() };
            return code;
        }
    };
    // SAFETY: current process HINSTANCE.
    let instance =
        unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(PCWSTR::null()) }
            .map(HINSTANCE::from)
            .unwrap_or_default();
    let code = match run_app(instance, &options) {
        Ok(c) => c,
        Err((stage, err)) => {
            if !options.selftest {
                write_startup_error(stage, 0);
            } else if !options.data.as_os_str().is_empty() {
                let _ = fs::create_dir_all(options.data.join("logs"));
                if let Ok(mut f) = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(options.data.join("logs").join("desktop.log"))
                {
                    let _ = writeln!(f, "SELFTEST FAIL: {err}");
                }
            }
            if !options.selftest && !options.background {
                let w_msg = wide(OsStr::new(&format!(
                    "{}\n\n{err}",
                    ui_text("native.ui_failed")
                )));
                let w_title = wide(OsStr::new(ui_text("native.start_failed")));
                // SAFETY: fatal startup error dialog.
                unsafe {
                    MessageBoxW(
                        None,
                        PCWSTR(w_msg.as_ptr()),
                        PCWSTR(w_title.as_ptr()),
                        MB_OK | MB_ICONERROR,
                    );
                }
            }
            1
        }
    };
    // SAFETY: paired with CoInitializeEx above.
    unsafe { CoUninitialize() };
    code
}

pub fn run_maintenance_cli() -> i32 {
    let args: Vec<String> = std::env::args().collect();
    match crate::desktop_maintenance::run(&args, APP_VERSION) {
        Ok(code) => {
            if code == 2 && args.get(1).map(String::as_str) != Some("--runtime-check") {
                eprintln!(
                    "PulseTraceMaintenance --close EXE | --backup SOURCE EMPTY_DEST | --import PORTABLE_DATA EMPTY_DEST | --runtime-check"
                );
            }
            code
        }
        Err(err) => {
            eprintln!("{err}");
            1
        }
    }
}
