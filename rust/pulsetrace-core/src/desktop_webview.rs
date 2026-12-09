//! Native Rust WebView2 host for the main PulseTrace desktop UI.
use crate::{desktop_security::wide, protocol, webview2_abi::*};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    ffi::{OsStr, c_void},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, E_FAIL, E_NOINTERFACE, GetLastError, HMODULE, HWND, LPARAM, RECT, S_OK,
            WPARAM,
        },
        Graphics::Gdi::InvalidateRect,
        Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
        System::{
            Com::{CoTaskMemFree, STGM_CREATE, STGM_SHARE_DENY_WRITE, STGM_WRITE},
            LibraryLoader::{
                GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
                LoadLibraryExW,
            },
            Threading::{OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess},
        },
        UI::{
            Shell::SHCreateStreamOnFileEx,
            WindowsAndMessaging::{GetClientRect, PostMessageW, WM_APP},
        },
    },
    core::{HRESULT, Interface, PCWSTR, PWSTR, s, w},
};

const TRUSTED_ORIGIN: &str = "https://pulsetrace.example/";
const DESKTOP_MESSAGE_LIMIT: usize = 4 * 1024 * 1024;

type AvailableFn = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;
type CreateEnvFn = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;

fn trusted(source: &str) -> bool {
    source.starts_with(TRUSTED_ORIGIN)
}

fn color_for_bg(rgb: u32, transparent: bool) -> CoreWebView2Color {
    if transparent {
        CoreWebView2Color {
            a: 0,
            r: 0,
            g: 0,
            b: 0,
        }
    } else {
        CoreWebView2Color {
            a: 255,
            r: (rgb & 0xFF) as u8,
            g: ((rgb >> 8) & 0xFF) as u8,
            b: ((rgb >> 16) & 0xFF) as u8,
        }
    }
}

struct Inner {
    window: HWND,
    data: PathBuf,
    assets: PathBuf,
    on_message: Rc<dyn Fn(Value)>,
    on_diagnostic: Rc<dyn Fn(String)>,
    loader: HMODULE,
    env: Option<ComPtr>,
    env5: Option<ComPtr>,
    exit_token: EventRegistrationToken,
    controller: Option<ComPtr>,
    view: Option<ComPtr>,
    generation: u64,
    creating: bool,
    ready: bool,
    closing: bool,
    browser_exited: bool,
    secure_forms: bool,
    fullscreen_layout: bool,
    browser_pid: u32,
    background: u32,
    transparent: bool,
}

impl Inner {
    fn fail(&mut self, hr: HRESULT, op: &str) {
        self.creating = false;
        self.ready = false;
        (self.on_diagnostic)(format!(
            "{op} failed (HRESULT {}). Use tray > Open to retry.",
            hr.0 as u32
        ));
        // SAFETY: live owner window.
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, true);
        }
        self.close();
    }

    fn close(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.creating = false;
        self.ready = false;
        if let Some(ctrl) = self.controller.take() {
            self.closing = self.env5.is_some() && !self.browser_exited;
            // SAFETY: live ICoreWebView2Controller on UI STA thread.
            unsafe {
                let _ = ctrl_close(&ctrl);
            }
        }
        self.view = None;
    }

    fn resize(&self) {
        if let Some(ctrl) = &self.controller {
            let mut bounds = RECT::default();
            // SAFETY: live owner window and controller on UI STA thread.
            unsafe {
                let _ = GetClientRect(self.window, &mut bounds);
                let _ = ctrl_put_bounds(ctrl, bounds);
            }
        }
    }

    fn set_background(&mut self, rgb: u32, transparent: bool) {
        self.background = rgb;
        self.transparent = transparent;
        if let Some(ctrl) = &self.controller
            && let Some(c2) = ctrl.query_interface(&IID_CTRL2)
        {
            // SAFETY: live ICoreWebView2Controller2 on UI STA thread.
            unsafe {
                let _ = ctrl2_put_bg_color(&c2, color_for_bg(rgb, transparent));
            }
        }
    }

    fn post(&self, json: &Value) {
        if let Some(view) = &self.view {
            let w_json = wide(OsStr::new(&json.to_string()));
            // SAFETY: live ICoreWebView2 and NUL-terminated UTF-16 JSON string.
            unsafe {
                let _ = wv2_post_json(view, PCWSTR(w_json.as_ptr()));
            }
        }
    }

    fn configure(weak: Weak<RefCell<Self>>, g: u64) {
        let Some(rc) = weak.upgrade() else {
            return;
        };
        let (view_ptr, assets) = {
            let mut s = rc.borrow_mut();
            let Some(view_raw) = s.view.as_ref().map(|v| v.as_ptr()) else {
                return;
            };
            // SAFETY: retain temporary COM ref so `s` can be mutated safely.
            let view = unsafe { ComPtr::retain(view_raw) }.unwrap();
            let Some(v3) = view.query_interface(&IID_WV2_3) else {
                s.fail(E_NOINTERFACE, "Virtual hostname mapping");
                return;
            };
            let w_assets = wide(s.assets.as_os_str());
            // SAFETY: maps virtual host to local web assets directory (DENY CORS).
            let hr = unsafe {
                wv2_3_set_virtual_host(&v3, w!("pulsetrace.example"), PCWSTR(w_assets.as_ptr()), 0)
            };
            if hr.is_err() {
                s.fail(hr, "Map local assets");
                return;
            }
            s.secure_forms = false;
            // SAFETY: live ICoreWebView2 settings configuration.
            if let Some(settings) = unsafe { wv2_get_settings(&view) } {
                // SAFETY: slots verified against WebView2.h ICoreWebView2Settings.
                unsafe {
                    let _ = put_bool_slot(&settings, 16, false); // put_AreHostObjectsAllowed
                    let _ = put_bool_slot(&settings, 8, false); // put_AreDefaultScriptDialogsEnabled
                    let _ = put_bool_slot(&settings, 12, false); // put_AreDevToolsEnabled
                    let _ = put_bool_slot(&settings, 10, false); // put_IsStatusBarEnabled
                }
                if let Some(s4) = settings.query_interface(&IID_SETTINGS4) {
                    // SAFETY: slots 26/28 verified against ICoreWebView2Settings4.
                    let ok = unsafe {
                        put_bool_slot(&s4, 26, false).is_ok()
                            && put_bool_slot(&s4, 28, false).is_ok()
                    };
                    s.secure_forms = ok;
                }
            }
            (view, s.assets.clone())
        };
        let _ = assets;
        let mut token = EventRegistrationToken::default();

        // NavigationStarting (slot 7)
        let h_nav = com_handler2::<*mut c_void, *mut c_void, _>(IID_NAV_STARTING, |_, args| {
            // SAFETY: slot 3 = get_Uri, slot 8 = put_Cancel.
            unsafe {
                if let Ok(uri) = raw_get_pwstr_slot(args, 3)
                    && !trusted(&uri)
                {
                    let _ = raw_put_bool_slot(args, 8, true);
                }
            }
            S_OK
        });
        // FrameNavigationStarting (slot 17)
        let h_frame = com_handler2::<*mut c_void, *mut c_void, _>(IID_NAV_STARTING, |_, args| {
            // SAFETY: slot 8 = put_Cancel.
            unsafe {
                let _ = raw_put_bool_slot(args, 8, true);
            }
            S_OK
        });
        // NewWindowRequested (slot 44)
        let h_new = com_handler2::<*mut c_void, *mut c_void, _>(IID_NEW_WINDOW, |_, args| {
            // SAFETY: slot 6 = put_Handled.
            unsafe {
                let _ = raw_put_bool_slot(args, 6, true);
            }
            S_OK
        });
        // PermissionRequested (slot 23)
        let h_perm = com_handler2::<*mut c_void, *mut c_void, _>(IID_PERMISSION, |_, args| {
            // SAFETY: slot 7 = put_State (2 = COREWEBVIEW2_PERMISSION_STATE_DENY).
            unsafe {
                let _ = raw_put_i32_slot(args, 7, 2);
            }
            S_OK
        });
        // WebMessageReceived (slot 34)
        let weak_msg = weak.clone();
        let h_msg = com_handler2::<*mut c_void, *mut c_void, _>(IID_WEB_MESSAGE, move |_, args| {
            let Some(rc) = weak_msg.upgrade() else {
                return S_OK;
            };
            let on_message = {
                let s = rc.borrow();
                if s.generation != g {
                    return S_OK;
                }
                s.on_message.clone()
            };
            // SAFETY: slot 3 = get_Source, slot 4 = get_WebMessageAsJson.
            let source = unsafe { raw_get_pwstr_slot(args, 3) }.unwrap_or_default();
            if !trusted(&source) {
                return S_OK;
            }
            // SAFETY: slot 4 = get_WebMessageAsJson.
            let Ok(raw) = (unsafe { raw_get_pwstr_slot(args, 4) }) else {
                return S_OK;
            };
            let mut request_id = Value::Null;
            let parsed = (|| -> Result<Value, String> {
                if raw.len() > DESKTOP_MESSAGE_LIMIT {
                    return Err("Message too large".into());
                }
                let res = protocol::call("parse", &json!({"text": raw}))?;
                request_id = res["request_id"].clone();
                if !res["error"].is_null() {
                    return Err(res["error"].as_str().unwrap_or("Invalid message").into());
                }
                Ok(res["request"].clone())
            })();
            match parsed {
                Ok(req) => on_message(req),
                Err(err) => {
                    rc.borrow().post(&json!({
                        "type": "response",
                        "request_id": request_id,
                        "ok": false,
                        "error": {"code": "INVALID_MESSAGE", "message": err},
                    }));
                }
            }
            S_OK
        });
        // NavigationCompleted (slot 15)
        let weak_done = weak.clone();
        let h_done =
            com_handler2::<*mut c_void, *mut c_void, _>(IID_NAV_COMPLETED, move |_, args| {
                let Some(rc) = weak_done.upgrade() else {
                    return S_OK;
                };
                // SAFETY: slot 3 = get_IsSuccess.
                let ok = unsafe { raw_get_bool_slot(args, 3) };
                let diag = {
                    let mut s = rc.borrow_mut();
                    if s.generation != g {
                        return S_OK;
                    }
                    s.ready = ok;
                    if ok {
                        if let Some(v) = &s.view {
                            // SAFETY: live ICoreWebView2.
                            s.browser_pid = unsafe { wv2_get_browser_pid(v) };
                        }
                        Some(s.on_diagnostic.clone())
                    } else {
                        s.fail(E_FAIL, "Load local page");
                        None
                    }
                };
                if let Some(d) = diag {
                    d("WebView2 local page loaded".into());
                }
                S_OK
            });
        // ProcessFailed (slot 25)
        let weak_fail = weak.clone();
        let h_fail = com_handler2::<*mut c_void, *mut c_void, _>(
            IID_PROCESS_FAILED,
            move |_, _| {
                let Some(rc) = weak_fail.upgrade() else {
                    return S_OK;
                };
                let (diag, win) = {
                    let mut s = rc.borrow_mut();
                    if s.generation != g {
                        return S_OK;
                    }
                    s.ready = false;
                    (s.on_diagnostic.clone(), s.window)
                };
                diag("WebView2 process failed. Tray > Open retries; capture core remains independent.".into());
                // SAFETY: posts recovery message to live owner window.
                unsafe {
                    let _ = PostMessageW(Some(win), WM_APP + 30, WPARAM(0), LPARAM(0));
                }
                S_OK
            },
        );

        let pairs = [
            (7, h_nav),
            (17, h_frame),
            (44, h_new),
            (23, h_perm),
            (34, h_msg),
            (15, h_done),
            (25, h_fail),
        ];
        let mut reg_ok = true;
        for (slot, handler) in pairs {
            // SAFETY: registers and releases our local reference to each COM handler.
            let hr = unsafe {
                let r = wv2_add_event(&view_ptr, slot, handler, &mut token);
                com_release(handler);
                r
            };
            if hr.is_err() {
                reg_ok = false;
            }
        }
        if !reg_ok {
            rc.borrow_mut().fail(E_FAIL, "Configure WebView2");
            return;
        }
        // SAFETY: navigates to virtual-host-mapped local index page.
        let _ = unsafe {
            wv2_navigate(
                &view_ptr,
                w!("https://pulsetrace.example/desktop/index.html"),
            )
        };
    }
}

pub(crate) struct WebViewHost {
    inner: Rc<RefCell<Inner>>,
}

impl WebViewHost {
    pub(crate) fn new(
        window: HWND,
        data: PathBuf,
        assets: PathBuf,
        on_message: Rc<dyn Fn(Value)>,
        on_diagnostic: Rc<dyn Fn(String)>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                window,
                data,
                assets,
                on_message,
                on_diagnostic,
                loader: HMODULE::default(),
                env: None,
                env5: None,
                exit_token: EventRegistrationToken::default(),
                controller: None,
                view: None,
                generation: 0,
                creating: false,
                ready: false,
                closing: false,
                browser_exited: false,
                secure_forms: false,
                fullscreen_layout: false,
                browser_pid: 0,
                background: 0x0014_1211,
                transparent: false,
            })),
        }
    }

    pub(crate) fn open(&self) {
        let (window, data, assets, g) = {
            let mut s = self.inner.borrow_mut();
            if s.ready || s.creating || s.closing {
                return;
            }
            if s.controller.is_some() {
                s.close();
                return;
            }
            if let Some(env5) = s.env5.take() {
                // SAFETY: removes registered BrowserProcessExited listener.
                unsafe {
                    let _ = env5_remove_browser_exited(&env5, s.exit_token);
                }
            }
            s.env = None;
            s.generation = s.generation.wrapping_add(1);
            s.creating = true;
            if s.loader.is_invalid() {
                let dll = s
                    .assets
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join("WebView2Loader.dll");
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
                        // SAFETY: reads thread-local Win32 error immediately after LoadLibraryExW.
                        let hr = unsafe { GetLastError() }.to_hresult();
                        s.fail(hr, "Load WebView2Loader.dll");
                        return;
                    }
                }
            }
            (s.window, s.data.clone(), s.assets.clone(), s.generation)
        };
        let _ = assets;
        let loader = self.inner.borrow().loader;
        // SAFETY: resolves standard WebView2Loader exports.
        let (avail_p, create_p) = unsafe {
            (
                GetProcAddress(loader, s!("GetAvailableCoreWebView2BrowserVersionString")),
                GetProcAddress(loader, s!("CreateCoreWebView2EnvironmentWithOptions")),
            )
        };
        let (Some(avail_p), Some(create_p)) = (avail_p, create_p) else {
            self.inner
                .borrow_mut()
                .fail(E_NOINTERFACE, "Resolve WebView2 Loader exports");
            return;
        };
        // SAFETY: exported signatures match WebView2.h.
        let available: AvailableFn = unsafe { std::mem::transmute(avail_p) };
        // SAFETY: exported signature matches WebView2.h.
        let create: CreateEnvFn = unsafe { std::mem::transmute(create_p) };
        let mut ver = PWSTR::null();
        // SAFETY: queries installed Evergreen WebView2 runtime version.
        let detected = unsafe { available(PCWSTR::null(), &mut ver) };
        if !ver.is_null() {
            // SAFETY: allocated via CoTaskMemAlloc.
            unsafe { CoTaskMemFree(Some(ver.0.cast())) };
        }
        if detected.is_err() {
            self.inner
                .borrow_mut()
                .fail(detected, "Evergreen WebView2 Runtime missing");
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        let env_handler =
            com_handler2::<HRESULT, *mut c_void, _>(IID_ENV_COMPLETED, move |hr, raw_env| {
                let Some(rc) = weak.upgrade() else {
                    return S_OK;
                };
                let (env_ptr, bg, transparent) = {
                    let mut s = rc.borrow_mut();
                    if s.generation != g {
                        return S_OK;
                    }
                    if hr.is_err() || raw_env.is_null() {
                        s.fail(hr, "Create environment");
                        return S_OK;
                    }
                    // SAFETY: borrows COM environment pointer from WebView2 callback.
                    let env = unsafe { ComPtr::retain(raw_env) }.unwrap();
                    s.browser_exited = false;
                    let env5 = env.query_interface(&IID_ENV5);
                    if let Some(ref e5) = env5 {
                        let weak_exit = Rc::downgrade(&rc);
                        let expected_env = env.as_ptr() as usize;
                        let h_exit = com_handler2::<*mut c_void, *mut c_void, _>(
                            IID_BROWSER_EXITED,
                            move |sender, _| {
                                if let Some(rc2) = weak_exit.upgrade() {
                                    let diag =
                                        {
                                            let mut s2 = rc2.borrow_mut();
                                            if s2.env.as_ref().is_some_and(|e| {
                                                e.as_ptr() as usize == expected_env
                                            }) && sender as usize == expected_env
                                            {
                                                s2.closing = false;
                                                s2.browser_exited = true;
                                                s2.browser_pid = 0;
                                                Some(s2.on_diagnostic.clone())
                                            } else {
                                                None
                                            }
                                        };
                                    if let Some(d) = diag {
                                        d("WebView2 browser process group exited".into());
                                    }
                                }
                                S_OK
                            },
                        );
                        // SAFETY: registers BrowserProcessExited handler and releases local ref.
                        unsafe {
                            let _ = env5_add_browser_exited(e5, h_exit, &mut s.exit_token);
                            com_release(h_exit);
                        }
                    }
                    s.env5 = env5;
                    let bg = s.background;
                    let transparent = s.transparent;
                    // SAFETY: retain temporary COM ref for controller creation outside borrow.
                    let retained = unsafe { ComPtr::retain(env.as_ptr()) }.unwrap();
                    s.env = Some(env);
                    (retained, bg, transparent)
                };
                let weak_ctrl = Rc::downgrade(&rc);
                let ctrl_handler = com_handler2::<HRESULT, *mut c_void, _>(
                    IID_CTRL_COMPLETED,
                    move |result, raw_ctrl| {
                        let Some(rc2) = weak_ctrl.upgrade() else {
                            if !raw_ctrl.is_null() {
                                // SAFETY: closes stale controller.
                                if let Some(c) = unsafe { ComPtr::retain(raw_ctrl) } {
                                    // SAFETY: closes stale controller.
                                    unsafe {
                                        let _ = ctrl_close(&c);
                                    }
                                }
                            }
                            return S_OK;
                        };
                        let ok = {
                            let mut s2 = rc2.borrow_mut();
                            if s2.generation != g {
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
                            s2.creating = false;
                            if result.is_err() || raw_ctrl.is_null() {
                                s2.fail(result, "Create controller");
                                return S_OK;
                            }
                            // SAFETY: adopts COM controller pointer.
                            let ctrl = unsafe { ComPtr::retain(raw_ctrl) }.unwrap();
                            // SAFETY: queries CoreWebView2 from live controller.
                            let view_res = unsafe { ctrl_get_webview(&ctrl) };
                            s2.controller = Some(ctrl);
                            let cur_bg = s2.background;
                            let cur_trans = s2.transparent;
                            s2.set_background(cur_bg, cur_trans);
                            match view_res {
                                Ok(v) => {
                                    s2.view = Some(v);
                                    true
                                }
                                Err(e) => {
                                    s2.fail(e, "Get CoreWebView2");
                                    false
                                }
                            }
                        };
                        if ok {
                            Inner::configure(Rc::downgrade(&rc2), g);
                            rc2.borrow().resize();
                        }
                        S_OK
                    },
                );
                let mut res = E_NOINTERFACE;
                if let Some(env10) = env_ptr.query_interface(&IID_ENV10) {
                    // SAFETY: creates WebView2 controller options on live Environment10.
                    if let Some(opts) = unsafe { env10_create_options(&env10) } {
                        if let Some(o3) = opts.query_interface(&IID_OPTS3) {
                            // SAFETY: sets initial WebView2 background before controller creation.
                            unsafe {
                                let _ = opts3_put_bg_color(&o3, color_for_bg(bg, transparent));
                            }
                        }
                        // SAFETY: creates controller with options.
                        res = unsafe {
                            env10_create_controller_with_options(
                                &env10,
                                window,
                                &opts,
                                ctrl_handler,
                            )
                        };
                    }
                }
                if res.is_err() {
                    // SAFETY: falls back to standard CreateCoreWebView2Controller.
                    res = unsafe { env_create_controller(&env_ptr, window, ctrl_handler) };
                }
                // SAFETY: releases our local ref to ctrl_handler.
                unsafe { com_release(ctrl_handler) };
                if res.is_err() {
                    rc.borrow_mut().fail(res, "Start controller creation");
                }
                S_OK
            });
        let user_data = wide(data.join("webview2").as_os_str());
        // SAFETY: starts async WebView2 environment creation and releases our ref to env_handler.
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
            self.inner
                .borrow_mut()
                .fail(res, "Start environment creation");
        }
    }

    pub(crate) fn close(&self) {
        self.inner.borrow_mut().close();
    }

    pub(crate) fn resize(&self) {
        self.inner.borrow().resize();
    }

    pub(crate) fn set_fullscreen_layout(&self, fullscreen: bool) {
        self.inner.borrow_mut().fullscreen_layout = fullscreen;
        self.resize();
    }

    pub(crate) fn set_test_zoom(&self, zoom: f64) -> bool {
        let s = self.inner.borrow();
        s.controller
            .as_ref()
            // SAFETY: live ICoreWebView2Controller.
            .is_some_and(|c| unsafe { ctrl_put_zoom(c, zoom) }.is_ok())
    }

    pub(crate) fn set_background(&self, rgb: u32, transparent: bool) {
        self.inner.borrow_mut().set_background(rgb, transparent);
    }

    pub(crate) fn set_visible(&self, visible: bool) {
        let s = self.inner.borrow();
        s.post(&json!({"type": "visibility", "visible": visible}));
        if let Some(ctrl) = &s.controller {
            // SAFETY: live ICoreWebView2Controller.
            unsafe {
                let _ = ctrl_put_visible(ctrl, visible);
            }
        }
    }

    pub(crate) fn post(&self, json: &Value) {
        self.inner.borrow().post(json);
    }

    pub(crate) fn ready(&self) -> bool {
        self.inner.borrow().ready
    }

    pub(crate) fn closing(&self) -> bool {
        self.inner.borrow().closing
    }

    pub(crate) fn secure_forms(&self) -> bool {
        self.inner.borrow().secure_forms
    }

    pub(crate) fn generation(&self) -> u64 {
        self.inner.borrow().generation
    }

    pub(crate) fn release_closed_environment(&self) {
        let mut s = self.inner.borrow_mut();
        if s.controller.is_none() && !s.creating && s.browser_exited {
            if let Some(env5) = s.env5.take() {
                // SAFETY: removes BrowserProcessExited listener before releasing env.
                unsafe {
                    let _ = env5_remove_browser_exited(&env5, s.exit_token);
                }
            }
            s.env = None;
        }
    }

    pub(crate) fn verify_hidden_ui(&self, complete: Box<dyn FnOnce(bool)>, zen: bool) {
        let (view, g) = {
            let s = self.inner.borrow();
            let Some(v) = &s.view else {
                complete(false);
                return;
            };
            // SAFETY: retains temporary COM ref for ExecuteScript call.
            (unsafe { ComPtr::retain(v.as_ptr()) }.unwrap(), s.generation)
        };
        let weak = Rc::downgrade(&self.inner);
        let mut cb = Some(complete);
        let handler = com_handler2::<HRESULT, PWSTR, _>(IID_EXEC_SCRIPT, move |hr, text| {
            let Some(rc) = weak.upgrade() else {
                return S_OK;
            };
            if rc.borrow().generation != g {
                return S_OK;
            }
            let ok = if hr.is_ok() && !text.is_null() {
                // SAFETY: WebView2 lends NUL-terminated UTF-16 JSON string during Invoke.
                let s = unsafe { text.to_string() }.unwrap_or_default();
                serde_json::from_str::<Value>(&s)
                    .ok()
                    .is_some_and(|v| v["hidden"] == true && v["timer"].as_i64() == Some(0))
            } else {
                false
            };
            if let Some(f) = cb.take() {
                f(ok);
            }
            S_OK
        });
        let script = if zen {
            w!(
                "({hidden: !nativeVisible && PulseZen.active && !PulseZen.running && document.getElementById('zen-canvas').width === 1, timer: refreshTimer})"
            )
        } else {
            w!("({hidden: !nativeVisible, timer: refreshTimer})")
        };
        // SAFETY: executes read-only diagnostic script and releases local handler ref.
        let hr = unsafe {
            let r = wv2_execute_script(&view, script, handler);
            com_release(handler);
            r
        };
        if hr.is_err() {
            // Handler was not invoked by WebView2; caller handles timeout if needed.
        }
    }

    pub(crate) fn capture_preview(&self, file: &Path, complete: Box<dyn FnOnce(bool)>) {
        let view = {
            let s = self.inner.borrow();
            let Some(v) = &s.view else {
                complete(false);
                return;
            };
            // SAFETY: retains temporary COM ref for CapturePreview call.
            unsafe { ComPtr::retain(v.as_ptr()) }.unwrap()
        };
        let w_file = wide(file.as_os_str());
        // SAFETY: creates writable COM IStream on file path.
        let Ok(stream) = (unsafe {
            SHCreateStreamOnFileEx(
                PCWSTR(w_file.as_ptr()),
                (STGM_CREATE | STGM_WRITE | STGM_SHARE_DENY_WRITE).0,
                FILE_ATTRIBUTE_NORMAL.0,
                true,
                None,
            )
        }) else {
            complete(false);
            return;
        };
        let mut cb = Some(complete);
        let handler = com_handler1::<HRESULT, _>(IID_CAPTURE_PREVIEW, move |hr| {
            if let Some(f) = cb.take() {
                f(hr.is_ok());
            }
            S_OK
        });
        // SAFETY: CapturePreview (0 = PNG) with live IStream and handler; releases local handler ref.
        let hr = unsafe {
            let r = wv2_capture_preview(&view, 0, stream.as_raw(), handler);
            com_release(handler);
            r
        };
        if hr.is_err() {
            // If CapturePreview failed synchronously, handler won't be called.
        }
    }

    pub(crate) fn crash_browser_for_test(&self) -> bool {
        let s = self.inner.borrow();
        if s.browser_pid == 0 || !s.ready {
            return false;
        }
        // SAFETY: terminates only this isolated test WebView2 browser process.
        unsafe {
            let Ok(h) = OpenProcess(
                PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
                false,
                s.browser_pid,
            ) else {
                return false;
            };
            let ok = TerminateProcess(h, 77).is_ok();
            let _ = CloseHandle(h);
            ok
        }
    }
}

impl Drop for WebViewHost {
    fn drop(&mut self) {
        let mut s = self.inner.borrow_mut();
        s.close();
        if let Some(env5) = s.env5.take() {
            // SAFETY: unregisters BrowserProcessExited listener.
            unsafe {
                let _ = env5_remove_browser_exited(&env5, s.exit_token);
            }
        }
        s.env = None;
    }
}
