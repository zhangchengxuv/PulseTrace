//! Native Rust CampusPortalHost: isolated WebView2 window for campus portal sync & field picking.
use crate::{campus, desktop_security::wide, webview2_abi::*};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    ffi::{OsStr, c_void},
    fs,
    mem::size_of,
    path::PathBuf,
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Foundation::{
            E_FAIL, E_NOINTERFACE, GetLastError, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, RECT,
            S_OK, WPARAM,
        },
        System::{
            LibraryLoader::{
                GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
                LoadLibraryExW,
            },
            RemoteDesktop::{
                NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
                WTSUnRegisterSessionNotification,
            },
        },
        UI::WindowsAndMessaging::{
            CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            GWLP_USERDATA, GetClientRect, GetWindowLongPtrW, HWND_TOP, IDC_ARROW, IsIconic,
            IsWindow, KillTimer, LoadCursorW, LoadIconW, PBT_APMRESUMEAUTOMATIC,
            PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, RegisterClassExW, SW_HIDE, SW_RESTORE, SW_SHOW,
            SW_SHOWNORMAL, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow, SetTimer,
            SetWindowLongPtrW, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY,
            WM_NCCREATE, WM_POWERBROADCAST, WM_SIZE, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW,
            WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
        },
    },
    core::{HRESULT, PCWSTR, PWSTR, s, w},
};

const PORTAL_CLASS: PCWSTR = w!("PulseTrace.CampusPortal");
const SCAN_TIMER: usize = 1;
const REFRESH_TIMER: usize = 2;
const IDI_PULSETRACE: usize = 101;

type CreateEnvFn = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;

fn trusted_source(source: &str, origins: &[String]) -> bool {
    let value = source.to_ascii_lowercase();
    origins
        .iter()
        .any(|origin| value == *origin || value.starts_with(&format!("{origin}/")))
}

fn campus_origin(url: &str) -> String {
    campus::call("origin", &json!({"value": url}))
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

struct Inner {
    instance: HINSTANCE,
    data: PathBuf,
    assets: PathBuf,
    on_event: Rc<dyn Fn(Value)>,
    on_diagnostic: Rc<dyn Fn(String)>,
    loader: HMODULE,
    window: HWND,
    env: Option<ComPtr>,
    controller: Option<ComPtr>,
    view: Option<ComPtr>,
    url: String,
    origin: String,
    rule: Value,
    allowed_origins: Vec<String>,
    refresh_minutes: u32,
    pending_picker: String,
    picker_request: u64,
    picker_armed: bool,
    show_requested: bool,
    creating: bool,
    ready: bool,
    navigating: bool,
    process_failed: bool,
    locked: bool,
    suspended: bool,
    generation: u64,
    lifecycle: u64,
    scan_round: u32,
}

impl Inner {
    fn fail(&mut self, hr: HRESULT, op: &str) {
        self.creating = false;
        self.ready = false;
        if !self.pending_picker.is_empty() {
            let field = std::mem::take(&mut self.pending_picker);
            self.picker_armed = false;
            self.picker_request = self.picker_request.wrapping_add(1);
            (self.on_event)(json!({"type": "campus_picker_failed", "field": field}));
        }
        let text = format!("Campus portal {op} failed (HRESULT {})", hr.0 as u32);
        (self.on_diagnostic)(text.clone());
        (self.on_event)(json!({"type": "campus_error", "message": text}));
    }

    fn set_refresh(&mut self, minutes: u32) {
        self.refresh_minutes = minutes.clamp(5, 1440);
        if !self.window.is_invalid() && !self.locked && !self.suspended {
            // SAFETY: live portal window.
            unsafe {
                let _ = SetTimer(
                    Some(self.window),
                    REFRESH_TIMER,
                    self.refresh_minutes * 60_000,
                    None,
                );
            }
        }
    }

    fn close_state(&mut self) -> HWND {
        self.picker_request = self.picker_request.wrapping_add(1);
        self.pending_picker.clear();
        self.picker_armed = false;
        self.navigating = false;
        self.generation = self.generation.wrapping_add(1);
        self.lifecycle = self.lifecycle.wrapping_add(1);
        let w = self.window;
        self.window = HWND::default();
        self.ready = false;
        self.creating = false;
        self.scan_round = 0;
        if let Some(ctrl) = self.controller.take() {
            // SAFETY: closes WebView2 controller.
            unsafe {
                let _ = ctrl_close(&ctrl);
            }
        }
        self.view = None;
        self.env = None;
        w
    }

    fn execute_engine(
        weak: Weak<RefCell<Self>>,
        expression: &str,
        complete: Box<dyn FnOnce(Value)>,
    ) {
        let Some(rc) = weak.upgrade() else {
            return;
        };
        let (view, assets) = {
            let s = rc.borrow();
            let Some(v) = &s.view else {
                complete(json!({}));
                return;
            };
            // SAFETY: retains temporary COM ref for ExecuteScript.
            (
                unsafe { ComPtr::retain(v.as_ptr()) }.unwrap(),
                s.assets.clone(),
            )
        };
        let Ok(engine) =
            fs::read_to_string(assets.join("web").join("desktop").join("campus-engine.js"))
        else {
            complete(json!({"error": "Cannot read campus engine"}));
            return;
        };
        let script = wide(OsStr::new(&format!("{engine}{expression}")));
        let mut cb = Some(complete);
        let handler = com_handler2::<HRESULT, PWSTR, _>(IID_EXEC_SCRIPT, move |hr, text| {
            if weak.upgrade().is_none() {
                return S_OK;
            }
            let val = if hr.is_ok() && !text.is_null() {
                // SAFETY: WebView2 lends NUL-terminated UTF-16 JSON string during Invoke.
                let s = unsafe { text.to_string() }.unwrap_or_default();
                serde_json::from_str::<Value>(&s)
                    .unwrap_or_else(|e| json!({"error": e.to_string()}))
            } else {
                json!({"error": "Campus script failed"})
            };
            if let Some(f) = cb.take() {
                f(val);
            }
            S_OK
        });
        // SAFETY: runs injected campus-engine script and releases local handler ref.
        unsafe {
            let _ = wv2_execute_script(&view, PCWSTR(script.as_ptr()), handler);
            com_release(handler);
        }
    }

    fn arm_picker(weak: Weak<RefCell<Self>>) {
        let Some(rc) = weak.upgrade() else {
            return;
        };
        let (request, generation, lifecycle, origin, field) = {
            let s = rc.borrow();
            if s.pending_picker.is_empty() || s.picker_armed || !s.ready || s.locked || s.suspended
            {
                return;
            }
            (
                s.picker_request,
                s.generation,
                s.lifecycle,
                s.origin.clone(),
                s.pending_picker.clone(),
            )
        };
        let expr = format!(
            ";location.origin==={}?PulseCampusEngine.installPicker(document,{},m=>chrome.webview.postMessage(m)):{{picker:'login_required'}}",
            json!(origin),
            json!(field)
        );
        let weak2 = weak.clone();
        Self::execute_engine(
            weak,
            &expr,
            Box::new(move |result| {
                let Some(rc2) = weak2.upgrade() else {
                    return;
                };
                let ev = {
                    let mut s = rc2.borrow_mut();
                    if request != s.picker_request
                        || generation != s.generation
                        || lifecycle != s.lifecycle
                        || s.pending_picker.is_empty()
                    {
                        return;
                    }
                    let state = result["picker"].as_str().unwrap_or("");
                    if state == "armed" {
                        s.picker_armed = true;
                        Some((
                            s.on_event.clone(),
                            json!({"type": "campus_picker_ready", "field": s.pending_picker}),
                        ))
                    } else if state == "login_required" {
                        Some((
                            s.on_event.clone(),
                            json!({"type": "campus_picker_pending", "field": s.pending_picker, "auth_required": true}),
                        ))
                    } else {
                        let f = std::mem::take(&mut s.pending_picker);
                        Some((
                            s.on_event.clone(),
                            json!({"type": "campus_picker_failed", "field": f}),
                        ))
                    }
                };
                if let Some((cb, payload)) = ev {
                    cb(payload);
                }
            }),
        );
    }

    fn run_scan(weak: Weak<RefCell<Self>>) {
        let Some(rc) = weak.upgrade() else {
            return;
        };
        let (generation, rule_json) = {
            let s = rc.borrow();
            if !s.ready || s.view.is_none() || s.locked || s.suspended {
                return;
            }
            (s.generation, s.rule.to_string())
        };
        let expr = format!(";PulseCampusEngine.scan(document,{rule_json})");
        let weak2 = weak.clone();
        Self::execute_engine(
            weak,
            &expr,
            Box::new(move |result| {
                let Some(rc2) = weak2.upgrade() else {
                    return;
                };
                let (on_event, origin, url, rule) = {
                    let s = rc2.borrow();
                    if !s.ready || s.locked || s.suspended || generation != s.generation {
                        return;
                    }
                    (
                        s.on_event.clone(),
                        s.origin.clone(),
                        s.url.clone(),
                        s.rule.clone(),
                    )
                };
                if !result.is_object() {
                    on_event(
                        json!({"type": "campus_error", "message": "Campus page is not ready for recognition"}),
                    );
                    return;
                }
                if result.get("error").is_some() {
                    on_event(json!({"type": "campus_error", "message": result["error"]}));
                    return;
                }
                if campus_origin(result["portal_url"].as_str().unwrap_or("")) != origin {
                    on_event(json!({"type": "campus_rule_stale"}));
                    return;
                }
                if result["auth_required"] == true {
                    on_event(json!({"type": "campus_auth_required"}));
                    return;
                }
                Self::arm_picker(weak2);
                let candidates = result
                    .get("candidates")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                on_event(json!({
                    "type": "campus_candidates",
                    "portal_origin": origin,
                    "candidates": candidates,
                    "ambiguous": candidates,
                }));
                if result["rule_valid"] == true && !result["snapshot"].is_null() {
                    let mut snap = result["snapshot"].clone();
                    snap["portal_url"] = json!(url);
                    on_event(json!({"type": "campus_snapshot", "snapshot": snap}));
                } else if !rule.is_null()
                    && result["missing"].as_array().is_some_and(|a| !a.is_empty())
                {
                    on_event(json!({"type": "campus_rule_stale", "missing": result["missing"]}));
                }
            }),
        );
    }

    fn initialize_webview(weak: Weak<RefCell<Self>>) {
        let Some(rc) = weak.upgrade() else {
            return;
        };
        let (loader, data, lifecycle) = {
            let mut s = rc.borrow_mut();
            s.creating = true;
            if s.loader.is_invalid() {
                let dll = s.assets.join("WebView2Loader.dll");
                let w_dll = wide(dll.as_os_str());
                // SAFETY: loads companion WebView2Loader.dll.
                match unsafe {
                    LoadLibraryExW(
                        PCWSTR(w_dll.as_ptr()),
                        None,
                        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
                    )
                } {
                    Ok(m) => s.loader = m,
                    Err(_) => {
                        // SAFETY: reads thread-local Win32 error.
                        let hr = unsafe { GetLastError() }.to_hresult();
                        s.fail(hr, "load");
                        return;
                    }
                }
            }
            (s.loader, s.data.clone(), s.lifecycle)
        };
        // SAFETY: resolves CreateCoreWebView2EnvironmentWithOptions.
        let Some(create_p) =
            (unsafe { GetProcAddress(loader, s!("CreateCoreWebView2EnvironmentWithOptions")) })
        else {
            rc.borrow_mut().fail(E_NOINTERFACE, "resolve loader");
            return;
        };
        // SAFETY: matches WebView2.h signature.
        let create: CreateEnvFn = unsafe { std::mem::transmute(create_p) };
        let weak_env = weak.clone();
        let env_handler = com_handler2::<HRESULT, *mut c_void, _>(
            IID_ENV_COMPLETED,
            move |hr, raw_env| {
                let Some(rc_env) = weak_env.upgrade() else {
                    return S_OK;
                };
                let (env_ptr, window) = {
                    let mut s = rc_env.borrow_mut();
                    if s.window.is_invalid() || s.lifecycle != lifecycle {
                        return S_OK;
                    }
                    if hr.is_err() || raw_env.is_null() {
                        s.fail(hr, "create environment");
                        return S_OK;
                    }
                    // SAFETY: adopts environment COM pointer.
                    let env = unsafe { ComPtr::retain(raw_env) }.unwrap();
                    // SAFETY: retains temporary ref for controller creation outside borrow.
                    let ret = unsafe { ComPtr::retain(env.as_ptr()) }.unwrap();
                    s.env = Some(env);
                    (ret, s.window)
                };
                let weak_ctrl = Rc::downgrade(&rc_env);
                let ctrl_handler = com_handler2::<HRESULT, *mut c_void, _>(
                    IID_CTRL_COMPLETED,
                    move |result, raw_ctrl| {
                        let Some(rc_c) = weak_ctrl.upgrade() else {
                            if !raw_ctrl.is_null() {
                                // SAFETY: retains stale controller to close it.
                                if let Some(c) = unsafe { ComPtr::retain(raw_ctrl) } {
                                    // SAFETY: closes stale controller.
                                    unsafe {
                                        let _ = ctrl_close(&c);
                                    }
                                }
                            }
                            return S_OK;
                        };
                        let view_ptr = {
                            let mut s = rc_c.borrow_mut();
                            if s.window.is_invalid() || s.lifecycle != lifecycle {
                                if !raw_ctrl.is_null() {
                                    // SAFETY: retains stale controller to close it.
                                    if let Some(c) = unsafe { ComPtr::retain(raw_ctrl) } {
                                        // SAFETY: closes stale controller.
                                        unsafe {
                                            let _ = ctrl_close(&c);
                                        }
                                    }
                                }
                                return S_OK;
                            }
                            s.creating = false;
                            if result.is_err() || raw_ctrl.is_null() {
                                s.fail(result, "create controller");
                                return S_OK;
                            }
                            // SAFETY: adopts controller COM pointer.
                            let ctrl = unsafe { ComPtr::retain(raw_ctrl) }.unwrap();
                            let mut bounds = RECT::default();
                            // SAFETY: configures initial visibility and bounds.
                            unsafe {
                                let _ = ctrl_put_visible(&ctrl, s.show_requested);
                                let _ = GetClientRect(s.window, &mut bounds);
                                let _ = ctrl_put_bounds(&ctrl, bounds);
                            }
                            // SAFETY: queries CoreWebView2 from live controller.
                            let Ok(view) = (unsafe { ctrl_get_webview(&ctrl) }) else {
                                s.fail(E_FAIL, "get browser");
                                return S_OK;
                            };
                            // SAFETY: queries WebView2 settings interface.
                            if let Some(settings) = unsafe { wv2_get_settings(&view) } {
                                // SAFETY: standard privacy/lockdown settings.
                                unsafe {
                                    let _ = put_bool_slot(&settings, 16, false);
                                    let _ = put_bool_slot(&settings, 8, false);
                                    let _ = put_bool_slot(&settings, 12, false);
                                    let _ = put_bool_slot(&settings, 10, false);
                                }
                                if let Some(s4) = settings.query_interface(&IID_SETTINGS4) {
                                    // SAFETY: disables password/autofill saving.
                                    unsafe {
                                        let _ = put_bool_slot(&s4, 26, false);
                                        let _ = put_bool_slot(&s4, 28, false);
                                    }
                                }
                            }
                            // SAFETY: retains temporary ref for handler registration outside borrow.
                            let ret = unsafe { ComPtr::retain(view.as_ptr()) }.unwrap();
                            s.controller = Some(ctrl);
                            s.view = Some(view);
                            ret
                        };

                        let mut token = EventRegistrationToken::default();
                        let w1 = Rc::downgrade(&rc_c);
                        let h_nav = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_NAV_STARTING,
                            move |_, args| {
                                if let Some(rc1) = w1.upgrade() {
                                    let mut s = rc1.borrow_mut();
                                    if s.lifecycle == lifecycle {
                                        // SAFETY: slot 3 = get_Uri, slot 8 = put_Cancel.
                                        let uri = unsafe { raw_get_pwstr_slot(args, 3) }
                                            .unwrap_or_default();
                                        if !trusted_source(&uri, &s.allowed_origins) {
                                            // SAFETY: cancels untrusted navigation.
                                            unsafe {
                                                let _ = raw_put_bool_slot(args, 8, true);
                                            }
                                        } else {
                                            s.generation = s.generation.wrapping_add(1);
                                            s.ready = false;
                                            s.navigating = true;
                                            s.picker_armed = false;
                                            // SAFETY: cancels pending scan timer during navigation.
                                            unsafe {
                                                let _ = KillTimer(Some(s.window), SCAN_TIMER);
                                            }
                                        }
                                    }
                                }
                                S_OK
                            },
                        );
                        let w2 = Rc::downgrade(&rc_c);
                        let h_frame = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_NAV_STARTING,
                            move |_, args| {
                                if let Some(rc2) = w2.upgrade() {
                                    let s = rc2.borrow();
                                    if s.lifecycle == lifecycle {
                                        // SAFETY: slot 3 = get_Uri, slot 8 = put_Cancel.
                                        let uri = unsafe { raw_get_pwstr_slot(args, 3) }
                                            .unwrap_or_default();
                                        if !trusted_source(&uri, &s.allowed_origins) {
                                            // SAFETY: cancels untrusted frame navigation.
                                            unsafe {
                                                let _ = raw_put_bool_slot(args, 8, true);
                                            }
                                        }
                                    }
                                }
                                S_OK
                            },
                        );
                        let w3 = Rc::downgrade(&rc_c);
                        let h_new = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_NEW_WINDOW,
                            move |_, args| {
                                if let Some(rc3) = w3.upgrade() {
                                    let s = rc3.borrow();
                                    if s.lifecycle == lifecycle {
                                        // SAFETY: slot 3 = get_Uri.
                                        let uri = unsafe { raw_get_pwstr_slot(args, 3) }
                                            .unwrap_or_default();
                                        // SAFETY: slot 6 = put_Handled.
                                        unsafe {
                                            let _ = raw_put_bool_slot(args, 6, true);
                                        }
                                        if trusted_source(&uri, &s.allowed_origins)
                                            && let Some(v) = &s.view
                                        {
                                            let w_u = wide(OsStr::new(&uri));
                                            // SAFETY: redirects trusted popup into same portal view.
                                            unsafe {
                                                let _ = wv2_navigate(v, PCWSTR(w_u.as_ptr()));
                                            }
                                        }
                                    }
                                }
                                S_OK
                            },
                        );
                        let h_perm = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_PERMISSION,
                            |_, args| {
                                // SAFETY: denies browser permissions.
                                unsafe {
                                    let _ = raw_put_i32_slot(args, 7, 2);
                                }
                                S_OK
                            },
                        );
                        let w5 = Rc::downgrade(&rc_c);
                        let h_msg = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_WEB_MESSAGE,
                            move |_, args| {
                                let Some(rc5) = w5.upgrade() else {
                                    return S_OK;
                                };
                                // SAFETY: slot 3 = get_Source.
                                let source =
                                    unsafe { raw_get_pwstr_slot(args, 3) }.unwrap_or_default();
                                // SAFETY: slot 4 = get_WebMessageAsJson.
                                let Ok(raw) = (unsafe { raw_get_pwstr_slot(args, 4) }) else {
                                    return S_OK;
                                };
                                let ev = {
                                    let mut s = rc5.borrow_mut();
                                    if s.lifecycle != lifecycle
                                        || !trusted_source(&source, &s.allowed_origins)
                                    {
                                        return S_OK;
                                    }
                                    if raw.len() > 65536 {
                                        Some((
                                            s.on_event.clone(),
                                            json!({"type": "campus_error", "message": "Campus message too large"}),
                                        ))
                                    } else {
                                        match serde_json::from_str::<Value>(&raw) {
                                            Ok(mut msg) => {
                                                if msg["type"].as_str() != Some("campus_candidate")
                                                {
                                                    Some((
                                                        s.on_event.clone(),
                                                        json!({"type": "campus_error", "message": "Campus page message type rejected"}),
                                                    ))
                                                } else if !s.picker_armed
                                                    || msg["field"].as_str()
                                                        != Some(s.pending_picker.as_str())
                                                {
                                                    None
                                                } else {
                                                    s.pending_picker.clear();
                                                    s.picker_armed = false;
                                                    s.picker_request =
                                                        s.picker_request.wrapping_add(1);
                                                    msg["portal_origin"] = json!(s.origin);
                                                    Some((s.on_event.clone(), msg))
                                                }
                                            }
                                            Err(e) => Some((
                                                s.on_event.clone(),
                                                json!({"type": "campus_error", "message": e.to_string()}),
                                            )),
                                        }
                                    }
                                };
                                if let Some((cb, payload)) = ev {
                                    cb(payload);
                                }
                                S_OK
                            },
                        );
                        let w6 = Rc::downgrade(&rc_c);
                        let h_done = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_NAV_COMPLETED,
                            move |_, args| {
                                let Some(rc6) = w6.upgrade() else {
                                    return S_OK;
                                };
                                // SAFETY: slot 3 = get_IsSuccess.
                                let ok = unsafe { raw_get_bool_slot(args, 3) };
                                let diag = {
                                    let mut s = rc6.borrow_mut();
                                    if s.lifecycle != lifecycle {
                                        return S_OK;
                                    }
                                    s.ready = ok;
                                    s.navigating = false;
                                    if ok {
                                        s.scan_round = 0;
                                        // SAFETY: schedules scan & refresh timers and WTS lock notifications.
                                        unsafe {
                                            let _ = SetTimer(Some(s.window), SCAN_TIMER, 800, None);
                                            let _ = SetTimer(
                                                Some(s.window),
                                                REFRESH_TIMER,
                                                s.refresh_minutes * 60_000,
                                                None,
                                            );
                                            let _ = WTSRegisterSessionNotification(
                                                s.window,
                                                NOTIFY_FOR_THIS_SESSION,
                                            );
                                        }
                                        Some(s.on_diagnostic.clone())
                                    } else {
                                        s.fail(E_FAIL, "navigate");
                                        None
                                    }
                                };
                                if let Some(d) = diag {
                                    d("Campus portal loaded".into());
                                    Self::arm_picker(Rc::downgrade(&rc6));
                                }
                                S_OK
                            },
                        );
                        let w7 = Rc::downgrade(&rc_c);
                        let h_fail = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_PROCESS_FAILED,
                            move |_, _| {
                                let Some(rc7) = w7.upgrade() else {
                                    return S_OK;
                                };
                                let ev = {
                                    let mut s = rc7.borrow_mut();
                                    if s.lifecycle != lifecycle {
                                        return S_OK;
                                    }
                                    s.generation = s.generation.wrapping_add(1);
                                    s.ready = false;
                                    s.process_failed = true;
                                    s.on_event.clone()
                                };
                                ev(
                                    json!({"type": "campus_error", "message": "Campus portal WebView2 process failed; retrying at the next sync"}),
                                );
                                S_OK
                            },
                        );

                        for (slot, h) in [
                            (7, h_nav),
                            (17, h_frame),
                            (44, h_new),
                            (23, h_perm),
                            (34, h_msg),
                            (15, h_done),
                            (25, h_fail),
                        ] {
                            // SAFETY: registers event handler and releases local COM ref.
                            unsafe {
                                let _ = wv2_add_event(&view_ptr, slot, h, &mut token);
                                com_release(h);
                            }
                        }

                        let nav_url = {
                            let s = rc_c.borrow();
                            if !s.locked && !s.suspended {
                                Some(s.url.clone())
                            } else {
                                None
                            }
                        };
                        if let Some(u) = nav_url {
                            let w_u = wide(OsStr::new(&u));
                            // SAFETY: navigates to configured portal URL.
                            unsafe {
                                let _ = wv2_navigate(&view_ptr, PCWSTR(w_u.as_ptr()));
                            }
                        }
                        S_OK
                    },
                );
                // SAFETY: creates controller and releases local handler ref.
                let res = unsafe {
                    let r = env_create_controller(&env_ptr, window, ctrl_handler);
                    com_release(ctrl_handler);
                    r
                };
                if res.is_err() {
                    rc_env.borrow_mut().fail(res, "start controller");
                }
                S_OK
            },
        );
        let user_data = wide(data.join("campus-webview2").as_os_str());
        // SAFETY: starts isolated campus WebView2 environment creation.
        let res = unsafe {
            let r = create(
                PCWSTR::null(),
                PCWSTR(user_data.as_ptr()),
                std::ptr::null_mut(),
                env_handler,
            );
            com_release(env_handler);
            r
        };
        if res.is_err() {
            rc.borrow_mut().fail(res, "start environment");
        }
    }
}

unsafe extern "system" fn portal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: GWLP_USERDATA stores a Weak<RefCell<Inner>> raw pointer set during WM_NCCREATE.
    if msg == WM_NCCREATE {
        // SAFETY: CREATESTRUCTW is valid during WM_NCCREATE.
        let cs = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        // SAFETY: stores caller-owned raw pointer in GWLP_USERDATA.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize) };
        // SAFETY: default NCCREATE handling.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: reads previously stored Weak pointer.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Weak<RefCell<Inner>>;
    if ptr.is_null() {
        // SAFETY: default processing when no state attached.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: `ptr` stays valid until WM_DESTROY frees it.
    let weak = unsafe { &*ptr }.clone();
    if msg == WM_DESTROY {
        // SAFETY: detaches and frees the boxed Weak<RefCell<Inner>>.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr as *mut Weak<RefCell<Inner>>));
        }
    }
    let Some(rc) = weak.upgrade() else {
        // SAFETY: owner already dropped.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    if rc.try_borrow_mut().is_err() {
        // SAFETY: reentrant Win32 dispatch while Inner is mutably borrowed.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    match msg {
        WM_SIZE => {
            let s = rc.borrow();
            if let Some(ctrl) = &s.controller {
                let mut r = RECT::default();
                // SAFETY: updates controller bounds on resize.
                unsafe {
                    let _ = GetClientRect(hwnd, &mut r);
                    let _ = ctrl_put_bounds(ctrl, r);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == SCAN_TIMER {
                let should_scan = {
                    let mut s = rc.borrow_mut();
                    let ready = s.ready;
                    s.scan_round += 1;
                    // SAFETY: updates or stops scan timer on live portal window.
                    unsafe {
                        if s.scan_round >= 3 {
                            let _ = KillTimer(Some(hwnd), SCAN_TIMER);
                        } else {
                            let _ = SetTimer(Some(hwnd), SCAN_TIMER, 2200, None);
                        }
                    }
                    ready
                };
                if should_scan {
                    Inner::run_scan(weak);
                }
                return LRESULT(0);
            }
            if wparam.0 == REFRESH_TIMER {
                let can_sync = {
                    let s = rc.borrow();
                    !s.locked && !s.suspended && s.pending_picker.is_empty()
                };
                if can_sync {
                    let handle = CampusPortalHandle { inner: rc };
                    let _ = handle.synchronize();
                }
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            let v = wparam.0 as u32;
            if v == WTS_SESSION_LOCK {
                let diag = {
                    let mut s = rc.borrow_mut();
                    s.locked = true;
                    s.generation = s.generation.wrapping_add(1);
                    s.ready = false;
                    // SAFETY: pauses timers during lock.
                    unsafe {
                        let _ = KillTimer(Some(hwnd), SCAN_TIMER);
                        let _ = KillTimer(Some(hwnd), REFRESH_TIMER);
                    }
                    s.on_diagnostic.clone()
                };
                diag("Campus portal paused while locked".into());
            } else if v == WTS_SESSION_UNLOCK {
                let sync = {
                    let mut s = rc.borrow_mut();
                    s.locked = false;
                    let ok = !s.suspended;
                    if ok {
                        let mins = s.refresh_minutes;
                        s.set_refresh(mins);
                    }
                    ok
                };
                if sync {
                    let handle = CampusPortalHandle { inner: rc };
                    let _ = handle.synchronize();
                }
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let v = wparam.0 as u32;
            if v == PBT_APMSUSPEND {
                let mut s = rc.borrow_mut();
                s.suspended = true;
                s.generation = s.generation.wrapping_add(1);
                s.ready = false;
                // SAFETY: pauses timers on suspend.
                unsafe {
                    let _ = KillTimer(Some(hwnd), SCAN_TIMER);
                    let _ = KillTimer(Some(hwnd), REFRESH_TIMER);
                }
            } else if v == PBT_APMRESUMEAUTOMATIC || v == PBT_APMRESUMESUSPEND {
                let sync = {
                    let mut s = rc.borrow_mut();
                    s.suspended = false;
                    let ok = !s.locked;
                    if ok {
                        let mins = s.refresh_minutes;
                        s.set_refresh(mins);
                    }
                    ok
                };
                if sync {
                    let handle = CampusPortalHandle { inner: rc };
                    let _ = handle.synchronize();
                }
            }
            LRESULT(1)
        }
        WM_CLOSE => {
            let handle = CampusPortalHandle { inner: rc };
            handle.hide();
            LRESULT(0)
        }
        WM_DESTROY => {
            let mut s = rc.borrow_mut();
            s.generation = s.generation.wrapping_add(1);
            s.lifecycle = s.lifecycle.wrapping_add(1);
            // SAFETY: cleans up timers and WTS notification on window destruction.
            unsafe {
                let _ = KillTimer(Some(hwnd), SCAN_TIMER);
                let _ = KillTimer(Some(hwnd), REFRESH_TIMER);
                let _ = WTSUnRegisterSessionNotification(hwnd);
            }
            if let Some(ctrl) = s.controller.take() {
                // SAFETY: closes controller.
                unsafe {
                    let _ = ctrl_close(&ctrl);
                }
            }
            s.view = None;
            s.env = None;
            s.window = HWND::default();
            s.ready = false;
            LRESULT(0)
        }
        // SAFETY: default window procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[derive(Clone)]
pub(crate) struct CampusPortalHandle {
    inner: Rc<RefCell<Inner>>,
}

pub(crate) struct CampusPortalHost {
    handle: CampusPortalHandle,
}

impl std::ops::Deref for CampusPortalHost {
    type Target = CampusPortalHandle;

    fn deref(&self) -> &Self::Target {
        &self.handle
    }
}

impl CampusPortalHost {
    pub(crate) fn new(
        instance: HINSTANCE,
        data: PathBuf,
        assets: PathBuf,
        on_event: Rc<dyn Fn(Value)>,
        on_diagnostic: Rc<dyn Fn(String)>,
    ) -> Self {
        Self {
            handle: CampusPortalHandle {
                inner: Rc::new(RefCell::new(Inner {
                    instance,
                    data,
                    assets,
                    on_event,
                    on_diagnostic,
                    loader: HMODULE::default(),
                    window: HWND::default(),
                    env: None,
                    controller: None,
                    view: None,
                    url: String::new(),
                    origin: String::new(),
                    rule: Value::Null,
                    allowed_origins: Vec::new(),
                    refresh_minutes: 5,
                    pending_picker: String::new(),
                    picker_request: 0,
                    picker_armed: false,
                    show_requested: false,
                    creating: false,
                    ready: false,
                    navigating: false,
                    process_failed: false,
                    locked: false,
                    suspended: false,
                    generation: 0,
                    lifecycle: 0,
                    scan_round: 0,
                })),
            },
        }
    }

    pub(crate) fn handle(&self) -> CampusPortalHandle {
        self.handle.clone()
    }
}

impl CampusPortalHandle {
    pub(crate) fn open(
        &self,
        url: &str,
        refresh_minutes: u32,
        rule: Value,
        mut allowed_origins: Vec<String>,
        background: bool,
    ) -> Result<(), String> {
        let normalized = campus::call("portal", &json!({"value": url}))?
            .as_str()
            .unwrap_or("")
            .to_owned();
        let origin = campus_origin(&normalized);
        if origin.is_empty() {
            return Err("Configure a campus portal URL first".into());
        }
        if allowed_origins.is_empty() {
            allowed_origins.push(origin.clone());
        }
        let need_close = {
            let s = self.inner.borrow();
            s.process_failed || (!s.window.is_invalid() && s.origin != origin)
        };
        if need_close {
            self.close();
            self.inner.borrow_mut().process_failed = false;
        }
        let need_init = {
            let mut s = self.inner.borrow_mut();
            s.show_requested = !background;
            s.url = normalized.clone();
            s.origin = origin;
            s.rule = rule;
            s.allowed_origins = allowed_origins;
            if s.window.is_invalid() {
                // SAFETY: loads standard arrow cursor.
                let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
                // SAFETY: loads app icon resource 101.
                let icon =
                    unsafe { LoadIconW(Some(s.instance), PCWSTR(IDI_PULSETRACE as *const u16)) }
                        .unwrap_or_default();
                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(portal_wnd_proc),
                    hInstance: s.instance,
                    hCursor: cursor,
                    lpszClassName: PORTAL_CLASS,
                    hIcon: icon,
                    hIconSm: icon,
                    ..Default::default()
                };
                // SAFETY: registers campus portal window class (idempotent if already registered).
                unsafe {
                    let _ = RegisterClassExW(&wc);
                }
                let weak_box = Box::into_raw(Box::new(Rc::downgrade(&self.inner)));
                // SAFETY: creates portal window; weak_box is reclaimed in WM_DESTROY or on error.
                let created = unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PORTAL_CLASS,
                        w!("PulseTrace · Campus Portal"),
                        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                        CW_USEDEFAULT,
                        CW_USEDEFAULT,
                        1000,
                        760,
                        None,
                        None,
                        Some(s.instance),
                        Some(weak_box.cast()),
                    )
                };
                match created {
                    Ok(h) => s.window = h,
                    Err(_) => {
                        // SAFETY: window creation failed, free weak_box immediately.
                        unsafe { drop(Box::from_raw(weak_box)) };
                        return Err("Cannot create campus portal window".into());
                    }
                }
            } else if !background {
                // SAFETY: raises existing portal window.
                unsafe {
                    let _ = SetWindowPos(
                        s.window,
                        Some(HWND_TOP),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                    );
                }
            }
            // SAFETY: shows/hides portal window.
            unsafe {
                let _ = ShowWindow(s.window, if background { SW_HIDE } else { SW_SHOWNORMAL });
                if !background {
                    let _ = SetForegroundWindow(s.window);
                }
            }
            if let Some(ctrl) = &s.controller {
                // SAFETY: updates controller visibility.
                unsafe {
                    let _ = ctrl_put_visible(ctrl, !background);
                }
            }
            s.set_refresh(refresh_minutes);
            if let Some(view) = &s.view {
                let w_u = wide(OsStr::new(&s.url));
                // SAFETY: navigates existing WebView2.
                unsafe {
                    let _ = wv2_navigate(view, PCWSTR(w_u.as_ptr()));
                }
                false
            } else {
                !s.creating
            }
        };
        if need_init {
            Inner::initialize_webview(Rc::downgrade(&self.inner));
        }
        Ok(())
    }

    pub(crate) fn hide(&self) {
        self.cancel_picker();
        let mut s = self.inner.borrow_mut();
        s.show_requested = false;
        if let Some(ctrl) = &s.controller {
            // SAFETY: hides WebView2 controller.
            unsafe {
                let _ = ctrl_put_visible(ctrl, false);
            }
        }
        if !s.window.is_invalid() {
            // SAFETY: hides portal window.
            unsafe {
                let _ = ShowWindow(s.window, SW_HIDE);
            }
        }
    }

    pub(crate) fn matches_scope(&self, context: &Value) -> bool {
        let s = self.inner.borrow();
        context["enabled"] == true
            && context["portal_url"].as_str() == Some(s.url.as_str())
            && context["allowed_origins"] == json!(s.allowed_origins)
    }

    pub(crate) fn set_refresh(&self, minutes: u32) {
        self.inner.borrow_mut().set_refresh(minutes);
    }

    pub(crate) fn update_rule(&self, rule: Value) {
        self.inner.borrow_mut().rule = rule;
    }

    pub(crate) fn close(&self) {
        let w = self.inner.borrow_mut().close_state();
        if !w.is_invalid() {
            // SAFETY: destroys owned portal window after releasing RefCell borrow so WM_DESTROY cannot reenter.
            unsafe {
                if IsWindow(Some(w)).as_bool() {
                    let _ = DestroyWindow(w);
                }
            }
        }
    }

    pub(crate) fn rescan(&self) -> Result<(), String> {
        if !self.inner.borrow().ready {
            return Err("Open and finish loading the campus portal first".into());
        }
        Inner::run_scan(Rc::downgrade(&self.inner));
        Ok(())
    }

    pub(crate) fn synchronize(&self) -> Result<(), String> {
        let reopen = {
            let s = self.inner.borrow();
            if s.process_failed {
                Some((
                    s.url.clone(),
                    s.refresh_minutes,
                    s.rule.clone(),
                    s.allowed_origins.clone(),
                    !s.show_requested,
                ))
            } else {
                None
            }
        };
        if let Some((url, mins, rule, origins, bg)) = reopen {
            return self.open(&url, mins, rule, origins, bg);
        }
        let (has_view, need_init, creating, on_event, url) = {
            let s = self.inner.borrow();
            (
                s.view.is_some(),
                !s.window.is_invalid() && !s.creating,
                s.creating,
                s.on_event.clone(),
                s.url.clone(),
            )
        };
        if !has_view {
            if need_init {
                Inner::initialize_webview(Rc::downgrade(&self.inner));
                return Ok(());
            }
            if creating {
                return Ok(());
            }
            return Err("Open the campus portal first".into());
        }
        on_event(json!({"type": "campus_syncing"}));
        let hr = {
            let s = self.inner.borrow();
            if let Some(v) = &s.view {
                let w_u = wide(OsStr::new(&url));
                // SAFETY: reloads configured GET URL.
                unsafe { wv2_navigate(v, PCWSTR(w_u.as_ptr())) }
            } else {
                E_FAIL
            }
        };
        if hr.is_err() {
            self.inner.borrow_mut().fail(hr, "synchronize");
        }
        Ok(())
    }

    pub(crate) fn pick(&self, field: &str) -> Result<(), String> {
        let reopen = {
            let s = self.inner.borrow();
            if s.window.is_invalid() || s.process_failed {
                Some((
                    s.url.clone(),
                    s.refresh_minutes,
                    s.rule.clone(),
                    s.allowed_origins.clone(),
                ))
            } else {
                None
            }
        };
        if let Some((url, mins, rule, origins)) = reopen {
            self.open(&url, mins, rule, origins, false)?;
        }
        let (arm_now, need_sync, on_event) = {
            let mut s = self.inner.borrow_mut();
            s.pending_picker = field.to_owned();
            s.picker_request = s.picker_request.wrapping_add(1);
            s.picker_armed = false;
            s.show_requested = true;
            // SAFETY: presents portal window and focuses WebView2.
            unsafe {
                let _ = ShowWindow(
                    s.window,
                    if IsIconic(s.window).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_SHOW
                    },
                );
                let _ = SetWindowPos(
                    s.window,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
                let _ = SetForegroundWindow(s.window);
            }
            if let Some(ctrl) = &s.controller {
                // SAFETY: shows and focuses WebView2 controller.
                unsafe {
                    let _ = ctrl_put_visible(ctrl, true);
                    let _ = ctrl_move_focus(ctrl, 0);
                }
            }
            let ready = s.ready && !s.locked && !s.suspended;
            let sync = !ready && !s.creating && !s.locked && !s.suspended && !s.navigating;
            (ready, sync, s.on_event.clone())
        };
        if arm_now {
            Inner::arm_picker(Rc::downgrade(&self.inner));
        } else {
            on_event(json!({"type": "campus_picker_pending", "field": field}));
            if need_sync {
                let _ = self.synchronize();
            }
        }
        Ok(())
    }

    pub(crate) fn cancel_picker(&self) {
        let (field, has_view, on_event) = {
            let mut s = self.inner.borrow_mut();
            if s.pending_picker.is_empty() {
                return;
            }
            let field = std::mem::take(&mut s.pending_picker);
            s.picker_request = s.picker_request.wrapping_add(1);
            s.picker_armed = false;
            (field, s.view.is_some(), s.on_event.clone())
        };
        if has_view {
            Inner::execute_engine(
                Rc::downgrade(&self.inner),
                ";PulseCampusEngine.cancelPicker(document)",
                Box::new(|_| {}),
            );
        }
        on_event(json!({"type": "campus_picker_cancelled", "field": field}));
    }
}

impl Drop for CampusPortalHost {
    fn drop(&mut self) {
        self.handle.close();
    }
}
