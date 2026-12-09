//! Minimal exact WebView2 COM ABI bindings derived from pinned WebView2.h.
#![allow(non_snake_case, dead_code)]
use std::{
    ffi::{OsString, c_void},
    os::windows::ffi::OsStringExt,
    sync::atomic::{AtomicU32, Ordering},
};
use windows::{
    Win32::{
        Foundation::{E_NOINTERFACE, HWND, RECT, S_OK},
        System::Com::CoTaskMemFree,
    },
    core::{BOOL, GUID, HRESULT, PCWSTR, PWSTR},
};

pub(crate) const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
pub(crate) const IID_ENV5: GUID = GUID::from_u128(0x319e423d_e0d7_4b8d_9254_ae9475de9b17);
pub(crate) const IID_ENV10: GUID = GUID::from_u128(0xee0eb9df_6f12_46ce_b53f_3f47b9c928e0);
pub(crate) const IID_OPTS3: GUID = GUID::from_u128(0xb32b191a_8998_57ca_b7cb_e04617e4ce4a);
pub(crate) const IID_CTRL2: GUID = GUID::from_u128(0xc979903e_d4ca_4228_92eb_47ee3fa96eab);
pub(crate) const IID_WV2_3: GUID = GUID::from_u128(0xa0d6df20_3b92_416d_aa0c_437a9c727857);
pub(crate) const IID_SETTINGS4: GUID = GUID::from_u128(0xcb56846c_4168_4d53_b04f_03b6d6796ff2);

pub(crate) const IID_ENV_COMPLETED: GUID = GUID::from_u128(0x4e8a3389_c9d8_4bd2_b6b5_124fee6cc14d);
pub(crate) const IID_CTRL_COMPLETED: GUID = GUID::from_u128(0x6c4819f3_c9b7_4260_8127_c9f5bde7f68c);
pub(crate) const IID_BROWSER_EXITED: GUID = GUID::from_u128(0xfa504257_a216_4911_a860_fe8825712861);
pub(crate) const IID_NAV_STARTING: GUID = GUID::from_u128(0x9adbe429_f36d_432b_9ddc_f8881fbd76e3);
pub(crate) const IID_NEW_WINDOW: GUID = GUID::from_u128(0xd4c185fe_c81c_4989_97af_2d3fa7ab5651);
pub(crate) const IID_PERMISSION: GUID = GUID::from_u128(0x15e1c6a3_c72a_4df3_91d7_d097fbec6bfd);
pub(crate) const IID_WEB_MESSAGE: GUID = GUID::from_u128(0x57213f19_00e6_49fa_8e07_898ea01ecbd2);
pub(crate) const IID_NAV_COMPLETED: GUID = GUID::from_u128(0xd33a35bf_1c49_4f98_93ab_006e0533fe1c);
pub(crate) const IID_PROCESS_FAILED: GUID = GUID::from_u128(0x79e0aea4_990b_42d9_aa1d_0fcc2e5bc7f1);
pub(crate) const IID_EXEC_SCRIPT: GUID = GUID::from_u128(0x49511172_cc67_4bca_9923_137112f4c4cc);
pub(crate) const IID_CAPTURE_PREVIEW: GUID =
    GUID::from_u128(0x697e05e9_3d8f_45fa_96f4_8ffe1ededaf5);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct EventRegistrationToken {
    pub value: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CoreWebView2Color {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Owned raw COM interface pointer with AddRef/Release RAII.
pub(crate) struct ComPtr(*mut c_void);

impl ComPtr {
    pub(crate) fn from_raw(ptr: *mut c_void) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }

    /// Adopts a borrowed COM pointer by calling AddRef.
    pub(crate) unsafe fn retain(ptr: *mut c_void) -> Option<Self> {
        if ptr.is_null() {
            return None;
        }
        // SAFETY: caller guarantees `ptr` is a live COM object with standard IUnknown vtable.
        unsafe {
            let vtbl = *(ptr as *const *const *const c_void);
            let add_ref: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vtbl.add(1));
            add_ref(ptr);
        }
        Some(Self(ptr))
    }

    pub(crate) fn as_ptr(&self) -> *mut c_void {
        self.0
    }

    pub(crate) fn vtbl(&self, index: usize) -> *const c_void {
        // SAFETY: `self.0` is a live COM interface pointer.
        unsafe {
            let vtbl = *(self.0 as *const *const *const c_void);
            *vtbl.add(index)
        }
    }

    pub(crate) fn query_interface(&self, iid: &GUID) -> Option<Self> {
        let mut out: *mut c_void = std::ptr::null_mut();
        // SAFETY: slot 0 is IUnknown::QueryInterface.
        let hr = unsafe {
            let qi: unsafe extern "system" fn(
                *mut c_void,
                *const GUID,
                *mut *mut c_void,
            ) -> HRESULT = std::mem::transmute(self.vtbl(0));
            qi(self.0, iid, &mut out)
        };
        if hr.is_ok() {
            Self::from_raw(out)
        } else {
            None
        }
    }
}

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: slot 2 is IUnknown::Release on this owned COM pointer.
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(self.vtbl(2));
                release(self.0);
            }
        }
    }
}

pub(crate) unsafe fn com_release(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: caller hands off one reference count on a live COM pointer.
        unsafe {
            let vtbl = *(ptr as *const *const *const c_void);
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vtbl.add(2));
            release(ptr);
        }
    }
}

pub(crate) fn take_cotask_string(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: `ptr` is a NUL-terminated UTF-16 string allocated via CoTaskMemAlloc.
    let s = unsafe {
        let mut len = 0usize;
        while *ptr.0.add(len) != 0 {
            len += 1;
        }
        OsString::from_wide(std::slice::from_raw_parts(ptr.0, len))
            .to_string_lossy()
            .into_owned()
    };
    // SAFETY: `ptr` was allocated by COM via CoTaskMemAlloc.
    unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
    s
}

// Generic 1-arg COM callback (e.g. CapturePreviewCompletedHandler: Invoke(HRESULT))
#[repr(C)]
struct Handler1Vtbl<A> {
    qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    invoke: unsafe extern "system" fn(*mut c_void, A) -> HRESULT,
}

#[repr(C)]
struct Handler1Box<A, F> {
    vtbl: *const Handler1Vtbl<A>,
    refs: AtomicU32,
    iid: GUID,
    func: F,
}

pub(crate) fn com_handler1<A: Copy, F: FnMut(A) -> HRESULT + 'static>(
    iid: GUID,
    func: F,
) -> *mut c_void {
    unsafe extern "system" fn qi<A, F>(
        this: *mut c_void,
        riid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT {
        // SAFETY: `this` is a live Handler1Box, `riid` and `out` are COM out-params.
        unsafe {
            let obj = &*(this as *const Handler1Box<A, F>);
            if *riid == IID_IUNKNOWN || *riid == obj.iid {
                obj.refs.fetch_add(1, Ordering::Relaxed);
                *out = this;
                S_OK
            } else {
                *out = std::ptr::null_mut();
                E_NOINTERFACE
            }
        }
    }
    unsafe extern "system" fn add_ref<A, F>(this: *mut c_void) -> u32 {
        // SAFETY: `this` is a live Handler1Box.
        unsafe {
            (*(this as *const Handler1Box<A, F>))
                .refs
                .fetch_add(1, Ordering::Relaxed)
                + 1
        }
    }
    unsafe extern "system" fn release<A, F>(this: *mut c_void) -> u32 {
        // SAFETY: `this` is a live Handler1Box; drops when last refcount hits 0.
        unsafe {
            let prev = (*(this as *const Handler1Box<A, F>))
                .refs
                .fetch_sub(1, Ordering::AcqRel);
            if prev == 1 {
                drop(Box::from_raw(this as *mut Handler1Box<A, F>));
            }
            prev - 1
        }
    }
    unsafe extern "system" fn invoke<A, F: FnMut(A) -> HRESULT>(
        this: *mut c_void,
        a: A,
    ) -> HRESULT {
        // SAFETY: WebView2 invokes handlers on the UI STA thread.
        unsafe { ((*(this as *mut Handler1Box<A, F>)).func)(a) }
    }
    let vtbl = Box::leak(Box::new(Handler1Vtbl::<A> {
        qi: qi::<A, F>,
        add_ref: add_ref::<A, F>,
        release: release::<A, F>,
        invoke: invoke::<A, F>,
    }));
    Box::into_raw(Box::new(Handler1Box {
        vtbl,
        refs: AtomicU32::new(1),
        iid,
        func,
    }))
    .cast()
}

// Generic 2-arg COM callback (all WebView2 event & async completion handlers)
#[repr(C)]
struct Handler2Vtbl<A, B> {
    qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    invoke: unsafe extern "system" fn(*mut c_void, A, B) -> HRESULT,
}

#[repr(C)]
struct Handler2Box<A, B, F> {
    vtbl: *const Handler2Vtbl<A, B>,
    refs: AtomicU32,
    iid: GUID,
    func: F,
}

pub(crate) fn com_handler2<A: Copy, B: Copy, F: FnMut(A, B) -> HRESULT + 'static>(
    iid: GUID,
    func: F,
) -> *mut c_void {
    unsafe extern "system" fn qi<A, B, F>(
        this: *mut c_void,
        riid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT {
        // SAFETY: `this` is a live Handler2Box, `riid` and `out` are COM out-params.
        unsafe {
            let obj = &*(this as *const Handler2Box<A, B, F>);
            if *riid == IID_IUNKNOWN || *riid == obj.iid {
                obj.refs.fetch_add(1, Ordering::Relaxed);
                *out = this;
                S_OK
            } else {
                *out = std::ptr::null_mut();
                E_NOINTERFACE
            }
        }
    }
    unsafe extern "system" fn add_ref<A, B, F>(this: *mut c_void) -> u32 {
        // SAFETY: `this` is a live Handler2Box.
        unsafe {
            (*(this as *const Handler2Box<A, B, F>))
                .refs
                .fetch_add(1, Ordering::Relaxed)
                + 1
        }
    }
    unsafe extern "system" fn release<A, B, F>(this: *mut c_void) -> u32 {
        // SAFETY: `this` is a live Handler2Box; drops when last refcount hits 0.
        unsafe {
            let prev = (*(this as *const Handler2Box<A, B, F>))
                .refs
                .fetch_sub(1, Ordering::AcqRel);
            if prev == 1 {
                drop(Box::from_raw(this as *mut Handler2Box<A, B, F>));
            }
            prev - 1
        }
    }
    unsafe extern "system" fn invoke<A, B, F: FnMut(A, B) -> HRESULT>(
        this: *mut c_void,
        a: A,
        b: B,
    ) -> HRESULT {
        // SAFETY: WebView2 invokes handlers on the UI STA thread.
        unsafe { ((*(this as *mut Handler2Box<A, B, F>)).func)(a, b) }
    }
    let vtbl = Box::leak(Box::new(Handler2Vtbl::<A, B> {
        qi: qi::<A, B, F>,
        add_ref: add_ref::<A, B, F>,
        release: release::<A, B, F>,
        invoke: invoke::<A, B, F>,
    }));
    Box::into_raw(Box::new(Handler2Box {
        vtbl,
        refs: AtomicU32::new(1),
        iid,
        func,
    }))
    .cast()
}

// Thin typed wrappers over exact vtable indices verified against WebView2.h
pub(crate) unsafe fn env_create_controller(
    env: &ComPtr,
    hwnd: HWND,
    handler: *mut c_void,
) -> HRESULT {
    // SAFETY: ICoreWebView2Environment slot 3 = CreateCoreWebView2Controller.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, HWND, *mut c_void) -> HRESULT =
            std::mem::transmute(env.vtbl(3));
        f(env.as_ptr(), hwnd, handler)
    }
}

pub(crate) unsafe fn env5_add_browser_exited(
    env5: &ComPtr,
    handler: *mut c_void,
    token: &mut EventRegistrationToken,
) -> HRESULT {
    // SAFETY: ICoreWebView2Environment5 slot 12 = add_BrowserProcessExited.
    unsafe {
        let f: unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut EventRegistrationToken,
        ) -> HRESULT = std::mem::transmute(env5.vtbl(12));
        f(env5.as_ptr(), handler, token)
    }
}

pub(crate) unsafe fn env5_remove_browser_exited(
    env5: &ComPtr,
    token: EventRegistrationToken,
) -> HRESULT {
    // SAFETY: ICoreWebView2Environment5 slot 13 = remove_BrowserProcessExited.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, EventRegistrationToken) -> HRESULT =
            std::mem::transmute(env5.vtbl(13));
        f(env5.as_ptr(), token)
    }
}

pub(crate) unsafe fn env10_create_options(env10: &ComPtr) -> Option<ComPtr> {
    let mut out: *mut c_void = std::ptr::null_mut();
    // SAFETY: ICoreWebView2Environment10 slot 20 = CreateCoreWebView2ControllerOptions.
    let hr = unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(env10.vtbl(20));
        f(env10.as_ptr(), &mut out)
    };
    if hr.is_ok() {
        ComPtr::from_raw(out)
    } else {
        None
    }
}

pub(crate) unsafe fn env10_create_controller_with_options(
    env10: &ComPtr,
    hwnd: HWND,
    options: &ComPtr,
    handler: *mut c_void,
) -> HRESULT {
    // SAFETY: ICoreWebView2Environment10 slot 21 = CreateCoreWebView2ControllerWithOptions.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, HWND, *mut c_void, *mut c_void) -> HRESULT =
            std::mem::transmute(env10.vtbl(21));
        f(env10.as_ptr(), hwnd, options.as_ptr(), handler)
    }
}

pub(crate) unsafe fn opts3_put_bg_color(opts3: &ComPtr, color: CoreWebView2Color) -> HRESULT {
    // SAFETY: ICoreWebView2ControllerOptions3 slot 10 = put_DefaultBackgroundColor.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, CoreWebView2Color) -> HRESULT =
            std::mem::transmute(opts3.vtbl(10));
        f(opts3.as_ptr(), color)
    }
}

pub(crate) unsafe fn ctrl_put_visible(ctrl: &ComPtr, visible: bool) -> HRESULT {
    // SAFETY: ICoreWebView2Controller slot 4 = put_IsVisible.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
            std::mem::transmute(ctrl.vtbl(4));
        f(ctrl.as_ptr(), BOOL::from(visible))
    }
}

pub(crate) unsafe fn ctrl_put_bounds(ctrl: &ComPtr, bounds: RECT) -> HRESULT {
    // SAFETY: ICoreWebView2Controller slot 6 = put_Bounds.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, RECT) -> HRESULT =
            std::mem::transmute(ctrl.vtbl(6));
        f(ctrl.as_ptr(), bounds)
    }
}

pub(crate) unsafe fn ctrl_put_zoom(ctrl: &ComPtr, zoom: f64) -> HRESULT {
    // SAFETY: ICoreWebView2Controller slot 8 = put_ZoomFactor.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, f64) -> HRESULT =
            std::mem::transmute(ctrl.vtbl(8));
        f(ctrl.as_ptr(), zoom)
    }
}

pub(crate) unsafe fn ctrl_move_focus(ctrl: &ComPtr, reason: i32) -> HRESULT {
    // SAFETY: ICoreWebView2Controller slot 12 = MoveFocus.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT =
            std::mem::transmute(ctrl.vtbl(12));
        f(ctrl.as_ptr(), reason)
    }
}

pub(crate) unsafe fn ctrl_close(ctrl: &ComPtr) -> HRESULT {
    // SAFETY: ICoreWebView2Controller slot 24 = Close.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void) -> HRESULT =
            std::mem::transmute(ctrl.vtbl(24));
        f(ctrl.as_ptr())
    }
}

pub(crate) unsafe fn ctrl_get_webview(ctrl: &ComPtr) -> Result<ComPtr, HRESULT> {
    let mut out: *mut c_void = std::ptr::null_mut();
    // SAFETY: ICoreWebView2Controller slot 25 = get_CoreWebView2.
    let hr = unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(ctrl.vtbl(25));
        f(ctrl.as_ptr(), &mut out)
    };
    if hr.is_ok() {
        ComPtr::from_raw(out).ok_or(HRESULT(-1))
    } else {
        Err(hr)
    }
}

pub(crate) unsafe fn ctrl2_put_bg_color(ctrl2: &ComPtr, color: CoreWebView2Color) -> HRESULT {
    // SAFETY: ICoreWebView2Controller2 slot 27 = put_DefaultBackgroundColor.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, CoreWebView2Color) -> HRESULT =
            std::mem::transmute(ctrl2.vtbl(27));
        f(ctrl2.as_ptr(), color)
    }
}

pub(crate) unsafe fn wv2_get_settings(wv2: &ComPtr) -> Option<ComPtr> {
    let mut out: *mut c_void = std::ptr::null_mut();
    // SAFETY: ICoreWebView2 slot 3 = get_Settings.
    let hr = unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(wv2.vtbl(3));
        f(wv2.as_ptr(), &mut out)
    };
    if hr.is_ok() {
        ComPtr::from_raw(out)
    } else {
        None
    }
}

pub(crate) unsafe fn wv2_navigate(wv2: &ComPtr, uri: PCWSTR) -> HRESULT {
    // SAFETY: ICoreWebView2 slot 5 = Navigate.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT =
            std::mem::transmute(wv2.vtbl(5));
        f(wv2.as_ptr(), uri)
    }
}

pub(crate) unsafe fn wv2_add_event(
    wv2: &ComPtr,
    slot: usize,
    handler: *mut c_void,
    token: &mut EventRegistrationToken,
) -> HRESULT {
    // SAFETY: caller supplies a valid add_* event registration slot on ICoreWebView2.
    unsafe {
        let f: unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut EventRegistrationToken,
        ) -> HRESULT = std::mem::transmute(wv2.vtbl(slot));
        f(wv2.as_ptr(), handler, token)
    }
}

pub(crate) unsafe fn wv2_execute_script(
    wv2: &ComPtr,
    script: PCWSTR,
    handler: *mut c_void,
) -> HRESULT {
    // SAFETY: ICoreWebView2 slot 29 = ExecuteScript.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, PCWSTR, *mut c_void) -> HRESULT =
            std::mem::transmute(wv2.vtbl(29));
        f(wv2.as_ptr(), script, handler)
    }
}

pub(crate) unsafe fn wv2_capture_preview(
    wv2: &ComPtr,
    format: i32,
    stream: *mut c_void,
    handler: *mut c_void,
) -> HRESULT {
    // SAFETY: ICoreWebView2 slot 30 = CapturePreview.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, i32, *mut c_void, *mut c_void) -> HRESULT =
            std::mem::transmute(wv2.vtbl(30));
        f(wv2.as_ptr(), format, stream, handler)
    }
}

pub(crate) unsafe fn wv2_post_json(wv2: &ComPtr, json_w: PCWSTR) -> HRESULT {
    // SAFETY: ICoreWebView2 slot 32 = PostWebMessageAsJson.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT =
            std::mem::transmute(wv2.vtbl(32));
        f(wv2.as_ptr(), json_w)
    }
}

pub(crate) unsafe fn wv2_get_browser_pid(wv2: &ComPtr) -> u32 {
    let mut pid = 0u32;
    // SAFETY: ICoreWebView2 slot 37 = get_BrowserProcessId.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT =
            std::mem::transmute(wv2.vtbl(37));
        let _ = f(wv2.as_ptr(), &mut pid);
    }
    pid
}

pub(crate) unsafe fn wv2_3_set_virtual_host(
    wv2_3: &ComPtr,
    host: PCWSTR,
    folder: PCWSTR,
    access_kind: i32,
) -> HRESULT {
    // SAFETY: ICoreWebView2_3 slot 71 = SetVirtualHostNameToFolderMapping.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, PCWSTR, PCWSTR, i32) -> HRESULT =
            std::mem::transmute(wv2_3.vtbl(71));
        f(wv2_3.as_ptr(), host, folder, access_kind)
    }
}

pub(crate) unsafe fn put_bool_slot(obj: &ComPtr, slot: usize, val: bool) -> HRESULT {
    // SAFETY: caller supplies a valid put_* BOOL setter slot on a live COM object.
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
            std::mem::transmute(obj.vtbl(slot));
        f(obj.as_ptr(), BOOL::from(val))
    }
}

pub(crate) unsafe fn raw_get_pwstr_slot(obj: *mut c_void, slot: usize) -> Result<String, HRESULT> {
    let mut raw = PWSTR::null();
    // SAFETY: caller supplies a live event args pointer and valid get_* PWSTR slot.
    let hr = unsafe {
        let vtbl = *(obj as *const *const *const c_void);
        let f: unsafe extern "system" fn(*mut c_void, *mut PWSTR) -> HRESULT =
            std::mem::transmute(*vtbl.add(slot));
        f(obj, &mut raw)
    };
    if hr.is_ok() {
        Ok(take_cotask_string(raw))
    } else {
        Err(hr)
    }
}

pub(crate) unsafe fn raw_put_bool_slot(obj: *mut c_void, slot: usize, val: bool) -> HRESULT {
    // SAFETY: caller supplies a live event args pointer and valid put_* BOOL slot.
    unsafe {
        let vtbl = *(obj as *const *const *const c_void);
        let f: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
            std::mem::transmute(*vtbl.add(slot));
        f(obj, BOOL::from(val))
    }
}

pub(crate) unsafe fn raw_get_bool_slot(obj: *mut c_void, slot: usize) -> bool {
    let mut val = BOOL(0);
    // SAFETY: caller supplies a live event args pointer and valid get_* BOOL slot.
    unsafe {
        let vtbl = *(obj as *const *const *const c_void);
        let f: unsafe extern "system" fn(*mut c_void, *mut BOOL) -> HRESULT =
            std::mem::transmute(*vtbl.add(slot));
        let _ = f(obj, &mut val);
    }
    val.as_bool()
}

pub(crate) unsafe fn raw_put_i32_slot(obj: *mut c_void, slot: usize, val: i32) -> HRESULT {
    // SAFETY: caller supplies a live event args pointer and valid put_* enum/i32 slot.
    unsafe {
        let vtbl = *(obj as *const *const *const c_void);
        let f: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT =
            std::mem::transmute(*vtbl.add(slot));
        f(obj, val)
    }
}
