//! C ABI boundary: synchronous buffers are borrowed, initialized, aligned and
//! disjoint. Opaque business handles are allocated, cloned and freed by Rust;
//! response bytes are borrowed by a noexcept callback. No Rust references,
//! allocator ownership or exceptions cross into C++.
use crate::{keyboard, mouse, packet};
use std::slice;

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_raw_host_new(
    mouse: *mut crate::input_state::State,
    seconds: u32,
    keyboard: bool,
    callbacks: bool,
    owner: *mut std::ffi::c_void,
    enabled: unsafe extern "C" fn(*mut std::ffi::c_void) -> bool,
    notify: unsafe extern "C" fn(*mut std::ffi::c_void, u32, u64, u64, u64),
    key: unsafe extern "C" fn(*mut std::ffi::c_void, usize, u16, u16, u16, i64),
    reply: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) -> *mut crate::raw_input_native::Host {
    // SAFETY: caller retains the mouse and noexcept callbacks through host delete,
    // on its input owner thread. No read view is active during construction.
    let valid = matches!(
        unsafe { mouse.as_ref() },
        Some(crate::input_state::State::Mouse(_))
    );
    let result = if valid {
        crate::raw_input_native::Host::new(
            mouse,
            seconds,
            keyboard,
            callbacks,
            crate::raw_input_native::Foreign {
                context: owner as usize,
                enabled,
                notify,
                keyboard: key,
            },
        )
    } else {
        Err("Rust mouse state unavailable".into())
    };
    let (handle, ok, error) = match result {
        Ok(host) => (Box::into_raw(Box::new(host)), true, String::new()),
        Err(error) => (std::ptr::null_mut(), false, error),
    };
    // SAFETY: constructor status is copied synchronously by the noexcept adapter.
    unsafe { reply(ok, error.as_ptr(), error.len(), context) };
    handle
}
#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_raw_host_delete(host: *mut crate::raw_input_native::Host) {
    if !host.is_null() {
        // SAFETY: unique handle returns on its input owner thread after run. Rc
        // keeps window callback data valid through synchronous DestroyWindow.
        drop(unsafe { Box::from_raw(host) });
    }
}
#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_raw_host_run(
    host: *const crate::raw_input_native::Host,
    reply: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    // SAFETY: owner retains host, mouse and callbacks throughout this blocking run.
    let result = unsafe { host.as_ref() }
        .ok_or("Rust input host unavailable".to_string())
        .and_then(|host| host.run());
    let (ok, error) = match result {
        Ok(()) => (true, String::new()),
        Err(error) => (false, error),
    };
    // SAFETY: synchronous noexcept adapter copies status without retaining bytes.
    unsafe { reply(ok, error.as_ptr(), error.len(), context) };
}
#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_raw_host_metrics(
    host: *const crate::raw_input_native::Host,
    output: *mut crate::raw_input_native::Metrics,
) {
    // SAFETY: single owner or stopped pump, with disjoint initialized output.
    unsafe {
        if let Some(host) = host.as_ref() {
            output.write(host.metrics());
        }
    }
}
#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
extern "C" fn pt_input_utc_now_ms() -> i64 {
    crate::raw_input_native::utc()
}

#[unsafe(no_mangle)]
extern "C" fn pt_input_state_new(
    kind: u32,
    capacity: usize,
    timeout: u32,
) -> *mut crate::input_state::State {
    crate::input_state::State::new(kind, capacity, timeout)
        .map_or(std::ptr::null_mut(), |state| Box::into_raw(Box::new(state)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_input_state_clone(
    state: *const crate::input_state::State,
) -> *mut crate::input_state::State {
    // SAFETY: caller borrows a live, non-mutating single-owner state for cloning.
    unsafe { state.as_ref() }.map_or(std::ptr::null_mut(), |state| {
        Box::into_raw(Box::new(state.clone()))
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_input_state_delete(state: *mut crate::input_state::State) {
    if !state.is_null() {
        // SAFETY: owner transfers its unique allocation after all read views end.
        drop(unsafe { Box::from_raw(state) });
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_input_state_command(
    state: *mut crate::input_state::State,
    operation: u32,
    value: u64,
) {
    // SAFETY: only the input owner mutates; no foreign read view is active.
    if let Some(state) = unsafe { state.as_mut() } {
        state.command(operation, value);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_mouse_state_view(
    state: *const crate::input_state::State,
    output: *mut crate::input_state::MouseView,
) {
    // SAFETY: live state plus an initialized disjoint writable output structure.
    // Returned spans are borrowed until the next mutation/destruction only.
    unsafe {
        if let Some(crate::input_state::State::Mouse(state)) = state.as_ref() {
            output.write(crate::input_state::MouseView {
                minutes: state.minutes.as_ptr(),
                capacity: state.minutes.len(),
                lifetime: &state.lifetime,
                diagnostics: &state.diagnostics,
                latest: state.latest,
            });
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_keyboard_state_view(
    state: *const crate::input_state::State,
    output: *mut crate::input_state::KeyboardView,
) {
    // SAFETY: same single-owner/disjoint-output contract as the mouse view above.
    unsafe {
        if let Some(crate::input_state::State::Keyboard(state)) = state.as_ref() {
            output.write(crate::input_state::KeyboardView {
                minutes: state.minutes.as_ptr(),
                capacity: state.minutes.len(),
                total: state.total,
                capacity_events: state.capacity_events,
            });
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_mouse_state_consume(
    state: *mut crate::input_state::State,
    sample: *const mouse::Sample,
) {
    // SAFETY: exclusive state and initialized disjoint sample are borrowed only
    // during this call; no foreign view may survive a mutation.
    unsafe {
        if let (Some(crate::input_state::State::Mouse(state)), Some(sample)) =
            (state.as_mut(), sample.as_ref())
        {
            state.consume(sample);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_keyboard_state_consume(
    state: *mut crate::input_state::State,
    device: usize,
    scan: u16,
    flags: u16,
    vk: u16,
    minute: i64,
) {
    // SAFETY: caller lends exclusive access on its input owner thread.
    unsafe {
        if let Some(crate::input_state::State::Keyboard(state)) = state.as_mut() {
            state.consume(device, scan, flags, vk, minute);
        }
    }
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_update_service_new(
    path: *const u16,
    path_len: usize,
    request: *const u8,
    request_len: usize,
    context: *mut std::ffi::c_void,
    callback: crate::update_service::Callback,
) -> *mut crate::update_service::Service {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    // SAFETY: caller lends native UTF-16 path and JSON for construction. The
    // foreign context remains owned until deletion has joined every Rust worker.
    let (path, request) = unsafe {
        (
            if path_len == 0 {
                &[]
            } else {
                slice::from_raw_parts(path, path_len)
            },
            slice::from_raw_parts(request, request_len),
        )
    };
    let Ok(p) = serde_json::from_slice::<serde_json::Value>(request) else {
        return std::ptr::null_mut();
    };
    let (Some(version), Some(pin)) = (p["version"].as_str(), p["pin"].as_str()) else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(crate::update_service::Service::new(
        PathBuf::from(OsString::from_wide(path)),
        version.into(),
        pin.as_bytes().to_vec(),
        p["native_transport"] == true,
        Some(crate::update_service::Foreign {
            context: context as usize,
            callback,
        }),
    )))
}
#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_update_service_delete(service: *mut crate::update_service::Service) {
    if !service.is_null() {
        // SAFETY: owner returns the unique handle after final public API use;
        // Drop cancels and joins before foreign callbacks may be destroyed.
        drop(unsafe { Box::from_raw(service) });
    }
}
#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_update_service_call(
    service: *const crate::update_service::Service,
    request: *const u8,
    len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> crate::models::Answer {
        // SAFETY: caller retains service/input for this call. Shared service
        // methods synchronize all worker, cancellation and status operations.
        let (service, request) = unsafe { (service.as_ref(), slice::from_raw_parts(request, len)) };
        let service = service.ok_or("Update service unavailable")?;
        let p: serde_json::Value = serde_json::from_slice(request).map_err(|e| e.to_string())?;
        service.command(
            p["operation"]
                .as_str()
                .ok_or("Invalid update service operation")?,
            &p["params"],
        )
    })();
    let (ok, value) = match result {
        Ok(value) => (true, value.to_string()),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback copies the borrowed result synchronously.
    unsafe { callback(ok, value.as_ptr(), value.len(), context) };
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_update_receive(
    request: *const u8,
    request_len: usize,
    ready: unsafe extern "C" fn(*mut std::ffi::c_void) -> bool,
    sink: unsafe extern "C" fn(*const u8, usize, *mut std::ffi::c_void) -> bool,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let work = (|| -> Result<(), String> {
        // SAFETY: caller borrows readable JSON for this synchronous request.
        let request = unsafe { slice::from_raw_parts(request, request_len) };
        let p: serde_json::Value =
            serde_json::from_slice(request).map_err(|_| "Invalid UTF-8 URL")?;
        crate::update_transport::receive(
            p["url"].as_str().ok_or("Invalid UTF-8 URL")?.into(),
            p["version"].as_str().ok_or("Invalid update version")?,
            p["limit"].as_u64().ok_or("Invalid update limit")?,
            // SAFETY: callbacks/context remain alive until this request finishes;
            // each chunk is borrowed only for the noexcept sink invocation.
            || unsafe { ready(context) },
            |bytes| {
                // SAFETY: context is alive and sink only borrows this live chunk.
                if unsafe { sink(bytes.as_ptr(), bytes.len(), context) } {
                    Ok(())
                } else {
                    Err("Update transport sink failed".into())
                }
            },
        )
    })();
    let (ok, error) = match work {
        Ok(()) => (true, String::new()),
        Err(error) => (false, error),
    };
    // SAFETY: callback copies borrowed status text before returning, cannot unwind.
    unsafe { callback(ok, error.as_ptr(), error.len(), context) };
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_update_file(
    operation: u32,
    path: *const u16,
    path_len: usize,
    pin: *const u8,
    pin_len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    let result = (|| -> crate::models::Answer {
        // SAFETY: caller lends a native Windows path and pin for this call.
        let (path, pin) = unsafe {
            (
                if path_len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(path, path_len)
                },
                if pin_len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(pin, pin_len)
                },
            )
        };
        let path = &path[..path.iter().position(|c| *c == 0).unwrap_or(path.len())];
        let path = PathBuf::from(OsString::from_wide(path));
        Ok(match operation {
            0 => serde_json::json!(crate::update_security::sha256_file(&path)?),
            1 => serde_json::json!(crate::update_security::trusted_installer(&path, pin)),
            2 => serde_json::json!(crate::update_security::pe64(&path)),
            _ => return Err("Invalid update file operation".into()),
        })
    })();
    let (ok, value) = match result {
        Ok(value) => (true, value.to_string()),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback copies result synchronously and retains no pointer.
    unsafe { callback(ok, value.as_ptr(), value.len(), context) };
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_update_feed(
    channel: *const u8,
    channel_len: usize,
    bytes: *const u8,
    len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> Result<String, String> {
        // SAFETY: adapter lends channel and original XML bytes for this call.
        // Zero lengths are accepted without constructing a null raw slice.
        let (channel, xml) = unsafe {
            (
                if channel_len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(channel, channel_len)
                },
                if len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(bytes, len)
                },
            )
        };
        let channel = std::str::from_utf8(channel).map_err(|_| "Invalid release feed")?;
        crate::update_native::github_feed_version(xml, channel)
    })();
    let (ok, value) = match result {
        Ok(value) => (true, value),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback synchronously copies result; no pointers escape.
    unsafe { callback(ok, value.as_ptr(), value.len(), context) };
}

#[unsafe(no_mangle)]
extern "C" fn pt_capture_window_new() -> *mut std::sync::Arc<crate::capture_gate::Window> {
    Box::into_raw(Box::new(std::sync::Arc::new(
        crate::capture_gate::Window::default(),
    )))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_capture_window_delete(
    window: *mut std::sync::Arc<crate::capture_gate::Window>,
) {
    if !window.is_null() {
        // SAFETY: the adapter returns its uniquely owned handle after final use.
        drop(unsafe { Box::from_raw(window) });
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_capture_window_load(
    window: *const std::sync::Arc<crate::capture_gate::Window>,
    index: usize,
) -> i64 {
    // SAFETY: adapter retains this shared owner while synchronously reading it.
    unsafe { window.as_ref() }.map_or(0, |w| w.load(index))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_capture_window_store(
    window: *const std::sync::Arc<crate::capture_gate::Window>,
    index: usize,
    value: i64,
) {
    // SAFETY: handle stays alive; Rust synchronizes all cutoff mutations.
    if let Some(window) = unsafe { window.as_ref() } {
        window.store(index, value);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_capture_window_compare(
    window: *const std::sync::Arc<crate::capture_gate::Window>,
    index: usize,
    expected: *mut i64,
    value: i64,
) -> bool {
    // SAFETY: owner handle lives for the call and expected is an exclusive native
    // i64 slot; it cannot alias Rust-owned window storage.
    unsafe {
        match (window.as_ref(), expected.as_mut()) {
            (Some(w), Some(e)) => w.compare(index, e, value),
            _ => false,
        }
    }
}
#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_ndis_set_window(
    model: *mut crate::models::Model,
    window: *const std::sync::Arc<crate::capture_gate::Window>,
) {
    // SAFETY: construction exclusively lends the model; a non-null initialized
    // owner is cloned so its cutoff state outlives native wrapper destruction.
    unsafe {
        if let Some(crate::models::Model::Ndis(capture)) = model.as_mut() {
            capture.set_window(window.as_ref().cloned());
        }
    }
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_process_gate_target(
    model: *const crate::models::Model,
) -> *const std::ffi::c_void {
    // SAFETY: constructor exclusively owns the model before starting a worker.
    match unsafe { model.as_ref() } {
        Some(crate::models::Model::Process(capture)) => capture.gate_target(),
        _ => std::ptr::null(),
    }
}
#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_process_gate(target: *const std::ffi::c_void, enabled: bool) {
    // SAFETY: this separate shared target stays alive until capture destruction;
    // gate updates may run concurrently with the worker's exclusive model calls.
    unsafe { crate::process_native::gate(target, enabled) };
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_ndis_set_gate(
    model: *mut crate::models::Model,
    callback: crate::ndis_native::GateCallback,
    context: *mut std::ffi::c_void,
) {
    // SAFETY: the native constructor exclusively owns this capture model and
    // registers a noexcept gate whose context survives the capture destructor.
    if let Some(crate::models::Model::Ndis(capture)) = unsafe { model.as_mut() } {
        capture.set_gate(callback, context as usize);
    }
}
#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
extern "C" fn pt_capture_clock() -> i64 {
    crate::ndis_native::clock()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pt_input_pause(model: *mut crate::models::Model, clear: bool) {
    // SAFETY: the core lends its exclusively locked snapshot model for this call.
    if let Some(crate::models::Model::Input(input)) = unsafe { model.as_mut() } {
        input.pause(clear);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_input_rows(
    model: *mut crate::models::Model,
    mice: *const mouse::Minute,
    mice_len: usize,
    keys: *const keyboard::Minute,
    keys_len: usize,
    lifetime: *const [mouse::Counts; 5],
    diagnostics: *const mouse::Diagnostics,
    keyboard_total: u64,
    keyboard_capacity: u64,
    minute: i64,
    now_ms: i64,
    active: bool,
    callback: unsafe extern "C" fn(*const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> crate::models::Answer {
        if mice_len > 120 || keys_len > 120 {
            return Err("Invalid input snapshot capacity".into());
        }
        // SAFETY: the input thread lends initialized, disjoint native layouts.
        // The snapshot model is exclusively locked; all buffers live through this
        // call. An empty mouse span may be null and is handled before borrowing.
        let (model, mice, keys, lifetime, diagnostics) = unsafe {
            (
                model.as_mut(),
                if mice_len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(mice, mice_len)
                },
                if keys_len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(keys, keys_len)
                },
                &*lifetime,
                &*diagnostics,
            )
        };
        let Some(crate::models::Model::Input(snapshot)) = model else {
            return Err("Input snapshot unavailable".into());
        };
        Ok(snapshot.tick(crate::input_snapshot::Input {
            mice,
            keys,
            lifetime,
            diagnostics,
            keyboard_total,
            keyboard_capacity,
            minute,
            now_ms,
            active,
        }))
    })();
    let out = match result {
        Ok(data) => serde_json::json!({"ok":true,"data":data}),
        Err(error) => serde_json::json!({"ok":false,"error":error}),
    }
    .to_string();
    // SAFETY: noexcept adapter copies the response before this string is dropped.
    unsafe { callback(out.as_ptr(), out.len(), context) };
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_new(
    path: *const u16,
    path_len: usize,
    version: *const u8,
    version_len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) -> *mut crate::core_service::Service {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    let result = (|| -> Result<*mut crate::core_service::Service, String> {
        // SAFETY: caller lends native UTF-16 path and UTF-8 version for this call.
        let (path, version) = unsafe {
            (
                if path_len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(path, path_len)
                },
                if version_len == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(version, version_len)
                },
            )
        };
        let version = std::str::from_utf8(version).map_err(|_| "Invalid version string")?;
        let service =
            crate::core_service::Service::new(PathBuf::from(OsString::from_wide(path)), version)?;
        Ok(Box::into_raw(Box::new(service)))
    })();
    match result {
        Ok(handle) => {
            // SAFETY: noexcept callback records success without retaining pointers.
            unsafe { callback(true, std::ptr::null(), 0, context) };
            handle
        }
        Err(error) => {
            // SAFETY: noexcept callback copies borrowed error text before returning.
            unsafe { callback(false, error.as_ptr(), error.len(), context) };
            std::ptr::null_mut()
        }
    }
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_delete(service: *mut crate::core_service::Service) {
    if !service.is_null() {
        // SAFETY: owner returns the unique handle after final public API use;
        // Drop stops and joins both Rust threads before freeing shared state.
        drop(unsafe { Box::from_raw(service) });
    }
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_call(
    service: *const crate::core_service::Service,
    request: *const u8,
    len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> crate::models::Answer {
        // SAFETY: caller retains service and request bytes for this synchronous call.
        let (service, request) = unsafe { (service.as_ref(), slice::from_raw_parts(request, len)) };
        let service = service.ok_or("Core service unavailable")?;
        let p: serde_json::Value = serde_json::from_slice(request).map_err(|e| e.to_string())?;
        service.command(
            p["operation"]
                .as_str()
                .ok_or("Invalid core service operation")?,
            &p["params"],
        )
    })();
    let (ok, value) = match result {
        Ok(value) => (true, value.to_string()),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback copies borrowed result synchronously.
    unsafe { callback(ok, value.as_ptr(), value.len(), context) };
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_request(
    service: *const crate::core_service::Service,
    campus_snapshot: bool,
    request: *const u8,
    len: usize,
    reply_context: *mut std::ffi::c_void,
    reply_invoke: unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize),
    reply_destroy: unsafe extern "C" fn(*mut std::ffi::c_void),
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    struct ForeignReply {
        context: usize,
        invoke: unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize),
        destroy: unsafe extern "C" fn(*mut std::ffi::c_void),
    }
    impl ForeignReply {
        fn send(self, response: serde_json::Value) {
            let bytes = response.to_string();
            let context = self.context;
            let invoke = self.invoke;
            std::mem::forget(self);
            // SAFETY: caller transferred heap ownership of reply_context; invoke
            // runs the noexcept C++ callback and deletes reply_context exactly once.
            unsafe {
                invoke(
                    context as *mut std::ffi::c_void,
                    bytes.as_ptr(),
                    bytes.len(),
                )
            };
        }
    }
    impl Drop for ForeignReply {
        fn drop(&mut self) {
            // SAFETY: reply was never invoked; destroy frees reply_context once.
            unsafe { (self.destroy)(self.context as *mut std::ffi::c_void) };
        }
    }
    let foreign = ForeignReply {
        context: reply_context as usize,
        invoke: reply_invoke,
        destroy: reply_destroy,
    };
    let result = (|| -> Result<(), String> {
        // SAFETY: caller retains service and request bytes for this synchronous call.
        let (service, request) = unsafe { (service.as_ref(), slice::from_raw_parts(request, len)) };
        let service = service.ok_or("Core service unavailable")?;
        let payload: serde_json::Value =
            serde_json::from_slice(request).map_err(|e| e.to_string())?;
        let reply: crate::core_service::Reply = Box::new(move |response| foreign.send(response));
        if campus_snapshot {
            service.save_campus_snapshot(payload, reply)
        } else {
            service.request(payload, reply)
        }
    })();
    let (ok, error) = match result {
        Ok(()) => (true, String::new()),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback copies borrowed status text synchronously.
    unsafe { callback(ok, error.as_ptr(), error.len(), context) };
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_capture_enabled(
    service: *const crate::core_service::Service,
) -> bool {
    // SAFETY: caller retains service handle while querying atomic capture state.
    unsafe { service.as_ref() }.is_some_and(|s| s.capture_enabled())
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_notify(
    service: *const crate::core_service::Service,
    event: u32,
    a: u64,
    b: u64,
    c: u64,
) {
    // SAFETY: caller retains service handle for this synchronous notification.
    if let Some(service) = unsafe { service.as_ref() } {
        service.notify(event, a, b, c);
    }
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_keyboard(
    service: *const crate::core_service::Service,
    device: usize,
    scan: u16,
    flags: u16,
    vk: u16,
    minute: i64,
) {
    // SAFETY: caller retains service handle for this synchronous key event.
    if let Some(service) = unsafe { service.as_ref() } {
        service.on_keyboard(device, scan, flags, vk, minute);
    }
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_service_on_tick(
    service: *const crate::core_service::Service,
    mouse: *const crate::input_state::State,
) {
    // SAFETY: caller retains service and mouse handles for this synchronous tick.
    let pair = unsafe { (service.as_ref(), mouse.as_ref()) };
    if let (Some(service), Some(crate::input_state::State::Mouse(mouse))) = pair {
        service.on_tick(mouse);
    }
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_core_execute(
    database: *mut crate::models::Model,
    monthly: *mut crate::models::Model,
    bytes: *const u8,
    len: usize,
    host: crate::cloud_service::Callback,
    context: *mut std::ffi::c_void,
    reply: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
) {
    struct Backend {
        database: *mut crate::models::Model,
        monthly: *mut crate::models::Model,
        host: crate::cloud_service::Foreign,
    }
    impl crate::core_logic::Backend for Backend {
        fn db(&mut self, op: &str, p: &serde_json::Value) -> crate::models::Answer {
            // SAFETY: the worker exclusively lends its database model for this
            // synchronous operation; this borrow ends before any host callback.
            let db = unsafe { self.database.as_mut() }
                .ok_or("SQLite database unavailable; recovery is pending")?;
            db.call(op, p)
        }
        fn monthly(&mut self, op: &str, p: &serde_json::Value) -> crate::models::Answer {
            // SAFETY: the worker lends its distinct archive model exclusively.
            // A missing optional archive is permitted only for conditional clear.
            let month = unsafe { self.monthly.as_mut() };
            if op == "clear_if_open" {
                if let Some(month) = month {
                    month.call("clear", p)?;
                }
                return Ok(serde_json::Value::Null);
            }
            month.ok_or("Monthly archive unavailable")?.call(op, p)
        }
        fn host(&mut self, op: &str, p: &serde_json::Value) -> crate::models::Answer {
            let (_, bytes) = self
                .host
                .call(serde_json::json!({"operation":op,"params":p}), &[])?;
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())
        }
    }
    let result = (|| -> crate::models::Answer {
        // SAFETY: readable request bytes live through this synchronous call.
        let input = unsafe { slice::from_raw_parts(bytes, len) };
        let p: serde_json::Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
        let mut backend = Backend {
            database,
            monthly,
            host: crate::cloud_service::Foreign {
                context: context as usize,
                callback: host,
            },
        };
        crate::core_logic::execute(&p["env"], &p["request"], &mut backend)
    })();
    let (ok, out) = match result {
        Ok(v) => (true, v.to_string()),
        Err(e) => (false, e),
    };
    // SAFETY: noexcept adapter copies the borrowed output before return.
    unsafe { reply(ok, out.as_ptr(), out.len(), context) };
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_cloud_service_new(
    bytes: *const u8,
    len: usize,
    context: *mut std::ffi::c_void,
    callback: crate::cloud_service::Callback,
) -> *mut crate::cloud_service::Service {
    // SAFETY: the constructor receives a readable UTF-8 JSON span. Callback
    // context is retained by the C++ owner until delete joins all Rust work.
    let input = unsafe { slice::from_raw_parts(bytes, len) };
    let Ok(p) = serde_json::from_slice::<serde_json::Value>(input) else {
        return std::ptr::null_mut();
    };
    let Some(path) = p["path"].as_str() else {
        return std::ptr::null_mut();
    };
    let Some(version) = p["version"].as_str() else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(crate::cloud_service::Service::new(
        path.into(),
        version.into(),
        crate::cloud_service::Foreign {
            context: context as usize,
            callback,
        },
        p["start"].as_bool().unwrap_or(true),
        p["native_transport"].as_bool().unwrap_or(false),
    )))
}
#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_cloud_service_delete(handle: *mut crate::cloud_service::Service) {
    if !handle.is_null() {
        // SAFETY: owner transfers the unique handle back after its final call.
        drop(unsafe { Box::from_raw(handle) });
    }
}
#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_cloud_service_call(
    handle: *const crate::cloud_service::Service,
    bytes: *const u8,
    len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> crate::models::Answer {
        // SAFETY: the owner keeps the service and input alive for this call.
        // Shared Rust methods synchronize their internal state.
        let (s, input) = unsafe { (handle.as_ref(), slice::from_raw_parts(bytes, len)) };
        let s = s.ok_or("CLOUD_STOPPED")?;
        let p: serde_json::Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
        let op = p["operation"].as_str().ok_or("CLOUD_UNKNOWN_OPERATION")?;
        if op == "stop" {
            s.stop();
            Ok(serde_json::Value::Null)
        } else {
            s.command(op, &p["params"])
        }
    })();
    let (ok, data) = match result {
        Ok(v) => (true, v.to_string()),
        Err(e) => (false, e),
    };
    // SAFETY: noexcept callback synchronously copies the result and retains no pointer.
    unsafe { callback(ok, data.as_ptr(), data.len(), context) };
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_cloud_https(
    request: *const u8,
    request_len: usize,
    bytes: *const u8,
    len: usize,
    ready: unsafe extern "C" fn(*mut std::ffi::c_void) -> bool,
    callback: unsafe extern "C" fn(bool, u32, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> Result<(u32, Vec<u8>), String> {
        // SAFETY: native adapter lends initialized JSON and an optional body for
        // this synchronous call. Empty body pointers need not be dereferenceable.
        let input = unsafe { slice::from_raw_parts(request, request_len) };
        let body = if len == 0 {
            &[]
        } else {
            // SAFETY: nonempty native body spans exactly len readable bytes.
            unsafe { slice::from_raw_parts(bytes, len) }
        };
        let params = serde_json::from_slice(input).map_err(|_| "CLOUD_INVALID_REQUEST")?;
        crate::cloud_http::request(&params, body, || {
            // SAFETY: noexcept cancellation hook/context survive this entire call.
            unsafe { ready(context) }
        })
    })();
    let (ok, status, data) = match result {
        Ok((status, body)) => (true, status, body),
        Err(error) => (false, 0, error.into_bytes()),
    };
    // SAFETY: native callback synchronously copies the borrowed owned result and
    // catches exceptions; no Rust allocator ownership or unwind crosses the ABI.
    unsafe { callback(ok, status, data.as_ptr(), data.len(), context) };
}
#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_cloud_bytes(
    request: *const u8,
    request_len: usize,
    bytes: *const u8,
    len: usize,
    hook: Option<unsafe extern "C" fn(*mut std::ffi::c_void) -> bool>,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let work = (|| -> Result<Vec<u8>, String> {
        // SAFETY: the desktop lends readable request/data spans for this call.
        // Empty spans may have null pointers and are never dereferenced.
        let req = unsafe { slice::from_raw_parts(request, request_len) };
        let data = if len == 0 {
            &[]
        } else {
            // SAFETY: nonempty input has len readable bytes.
            unsafe { slice::from_raw_parts(bytes, len) }
        };
        let p: serde_json::Value = serde_json::from_slice(req).map_err(|e| e.to_string())?;
        let op = p["operation"].as_str().ok_or("CLOUD_UNKNOWN_OPERATION")?;
        if op == "apply" {
            let data = std::path::Path::new(p["path"].as_str().ok_or("CLOUD_RESTORE_INVALID")?);
            let v = crate::cloud_archive::apply(data, || {
                if let Some(f) = hook {
                    // SAFETY: optional noexcept callback and context remain valid for the synchronous restore.
                    if !unsafe { f(context) } {
                        return Err("CLOUD_RESTORE_FAILED".into());
                    }
                }
                Ok(())
            })?;
            serde_json::to_vec(&v).map_err(|e| e.to_string())
        } else {
            crate::cloud_archive::binary(op, &p, data)
        }
    })();
    let (ok, data) = match work {
        Ok(v) => (true, v),
        Err(e) => (false, e.into_bytes()),
    };
    // SAFETY: callback copies this owned result before return and cannot unwind.
    unsafe { callback(ok, data.as_ptr(), data.len(), context) };
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_activity_index(
    module: *const u8,
    module_length: usize,
    metric: *const u8,
    metric_length: usize,
) -> i32 {
    // SAFETY: the adapter lends readable byte spans of the given lengths. Empty
    // spans may have a null pointer and are handled without a raw slice borrow.
    let (module, metric) = unsafe {
        (
            if module_length == 0 {
                &[]
            } else {
                slice::from_raw_parts(module, module_length)
            },
            if metric_length == 0 {
                &[]
            } else {
                slice::from_raw_parts(metric, metric_length)
            },
        )
    };
    match module {
        b"keyboard" => 0,
        b"coverage" if metric == b"observed_ms" => 3,
        b"network"
            if matches!(
                metric,
                b"interface_upload_bytes" | b"interface_download_bytes"
            ) =>
        {
            4
        }
        b"mouse"
            if matches!(
                metric,
                b"left" | b"right" | b"middle" | b"mouse4" | b"mouse5"
            ) =>
        {
            1
        }
        b"mouse" if matches!(metric, b"wheel_up_events" | b"wheel_down_events") => 2,
        _ => -1,
    }
}
#[cfg(feature = "sqlite")]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_database_visit(
    model: *const crate::models::Model,
    callback: unsafe extern "C" fn(*const u8, usize, *mut std::ffi::c_void) -> bool,
    context: *mut std::ffi::c_void,
) {
    // SAFETY: adapter lends a live model only long enough to clone connection
    // ownership. No borrow of the original model is held across visitor calls.
    let snapshot = unsafe { model.as_ref() }.and_then(|model| {
        if let crate::models::Model::Database(db) = model {
            Some(db.snapshot())
        } else {
            None
        }
    });
    let mut cancelled = false;
    let result = if let Some(db) = snapshot {
        db.visit_traffic(|session, rows| {
            let response = serde_json::json!({"ok":true,"session":session,"rows":rows}).to_string();
            // SAFETY: callback is noexcept and borrows response bytes synchronously;
            // false aborts enumeration and preserves the C++ exception for rethrow.
            if !unsafe { callback(response.as_ptr(), response.len(), context) } {
                cancelled = true;
                return Err("Visitor cancelled".into());
            }
            Ok(())
        })
    } else {
        Err("SQLite database unavailable".into())
    };
    if let Err(error) = result
        && !cancelled
    {
        let response = serde_json::json!({"ok":false,"error":error}).to_string();
        // SAFETY: same synchronous callback contract; error bytes live until return.
        unsafe { callback(response.as_ptr(), response.len(), context) };
    }
}
#[unsafe(no_mangle)]
extern "C" fn pt_process_lifetime_contains(birth: u64, exit: u64, first: u64, last: u64) -> bool {
    birth != 0 && first <= last && birth <= first && (exit == 0 || exit >= last)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_quote_windows_argument(
    input: *const u16,
    length: usize,
    output: *mut u16,
    capacity: usize,
) -> usize {
    // SAFETY: nonempty input has length initialized UTF-16 code units. Empty
    // strings may have a null pointer and do not need a borrowed raw slice.
    let input = if length == 0 {
        &[]
    } else {
        // SAFETY: nonempty input has length initialized UTF-16 code units.
        unsafe { slice::from_raw_parts(input, length) }
    };
    let mut quoted = Vec::with_capacity(length.saturating_mul(2).saturating_add(2));
    quoted.push(34);
    let mut slashes = 0;
    for &c in input {
        if c == 92 {
            slashes += 1;
            continue;
        }
        quoted.extend(std::iter::repeat_n(
            92,
            slashes * if c == 34 { 2 } else { 1 },
        ));
        if c == 34 {
            quoted.push(92);
        }
        quoted.push(c);
        slashes = 0;
    }
    quoted.extend(std::iter::repeat_n(92, slashes * 2));
    quoted.push(34);
    if capacity >= quoted.len() {
        // SAFETY: caller supplies a separate output buffer of capacity initialized
        // u16 elements. The borrowed input is no longer read during this copy.
        (unsafe { slice::from_raw_parts_mut(output, capacity) })[..quoted.len()]
            .copy_from_slice(&quoted);
    }
    quoted.len()
}

#[unsafe(no_mangle)]
extern "C" fn pt_model_new(kind: u32) -> *mut crate::models::Model {
    crate::models::Model::new(kind).map_or(std::ptr::null_mut(), |v| Box::into_raw(Box::new(v)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_model_counter(model: *const crate::models::Model) -> u64 {
    // SAFETY: the adapter lends an immutable live handle for this synchronous read.
    unsafe { model.as_ref() }.map_or(0, crate::models::Model::counter)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_model_clone(
    model: *const crate::models::Model,
) -> *mut crate::models::Model {
    // SAFETY: nonnull handles originate from new/clone and remain live for this call.
    unsafe { model.as_ref() }
        .and_then(crate::models::Model::duplicate)
        .map_or(std::ptr::null_mut(), |v| Box::into_raw(Box::new(v)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_model_delete(model: *mut crate::models::Model) {
    if !model.is_null() {
        // SAFETY: the adapter transfers this unique live handle exactly once.
        drop(unsafe { Box::from_raw(model) });
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_model_call(
    model: *mut crate::models::Model,
    bytes: *const u8,
    length: usize,
    callback: unsafe extern "C" fn(*const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> crate::models::Answer {
        // SAFETY: adapter lends length readable bytes for this synchronous call.
        let input = unsafe { slice::from_raw_parts(bytes, length) };
        let request: serde_json::Value =
            serde_json::from_slice(input).map_err(|e| e.to_string())?;
        let operation = request["operation"]
            .as_str()
            .ok_or("Invalid model operation")?;
        #[cfg(all(windows, feature = "sqlite"))]
        // SAFETY: Traffic's variant is fixed for its entire owned handle lifetime.
        // Its shared API uses only internal locks/atomics, including worker join;
        // callers retain the handle until every concurrent API call completes.
        if let Some(crate::models::Model::Traffic(capture)) = unsafe { model.as_ref() } {
            return capture.call(operation, &request["params"]);
        }
        #[cfg(all(windows, feature = "native-windows"))]
        // SAFETY: MusicNative has a fixed variant and an internally synchronized
        // shared API. Its adapter retains the handle across concurrent calls.
        if let Some(crate::models::Model::MusicNative(capture)) = unsafe { model.as_ref() } {
            return capture.call(operation, &request["params"]);
        }
        // SAFETY: all other models retain the adapter's exclusive-call contract.
        // This short borrow is never used for the shared variants above.
        let model = unsafe { model.as_mut() }.ok_or("Rust model unavailable")?;
        model.call(operation, &request["params"])
    })();
    let response = match result {
        Ok(data) => serde_json::json!({"ok":true,"data":data}),
        Err(error) => serde_json::json!({"ok":false,"error":error}),
    }
    .to_string();
    // SAFETY: adapter callback is valid and noexcept. response is alive for the
    // synchronous callback, which copies bytes and never retains their pointer.
    unsafe { callback(response.as_ptr(), response.len(), context) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pt_mouse_consume(
    devices: *mut mouse::DeviceState,
    minutes: *mut mouse::Minute,
    capacity: usize,
    lifetime: *mut [mouse::Counts; 5],
    diagnostics: *mut mouse::Diagnostics,
    latest: *mut i64,
    double_click_ms: u32,
    sample: *const mouse::Sample,
) {
    if !(1..=10080).contains(&capacity) {
        return;
    }
    // SAFETY: rust_core.hpp requires valid, nonaliasing storage for 64 devices,
    // capacity initialized minutes, five lifetime counts and each scalar/sample.
    unsafe {
        mouse::Monitor {
            devices: slice::from_raw_parts_mut(devices, 64),
            minutes: slice::from_raw_parts_mut(minutes, capacity),
            lifetime: &mut *lifetime,
            diagnostics: &mut *diagnostics,
            latest_minute: &mut *latest,
            double_click_ms,
        }
        .consume(&*sample);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pt_mouse_remove_device(devices: *mut mouse::DeviceState, id: usize) {
    // SAFETY: adapter supplies exclusive access to exactly 64 initialized states.
    for state in unsafe { slice::from_raw_parts_mut(devices, 64) } {
        if state.used != 0 && state.device == id {
            *state = mouse::DeviceState::default();
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pt_mouse_query(
    minutes: *const mouse::Minute,
    capacity: usize,
    latest: i64,
    from: i64,
    to: i64,
    width: i64,
    output: *mut mouse::Minute,
    output_capacity: usize,
) -> usize {
    if !(1..=10080).contains(&capacity) {
        return 0;
    }
    // SAFETY: adapter provides capacity readable initialized minutes.
    let rows = unsafe { slice::from_raw_parts(minutes, capacity) };
    if output_capacity == 0 {
        return mouse::query_capacity(rows, latest, from, to);
    }
    // SAFETY: output_capacity writable initialized output rows are held in
    // separate storage, alive for the entire call.
    unsafe {
        mouse::query(
            rows,
            latest,
            from,
            to,
            width,
            slice::from_raw_parts_mut(output, output_capacity),
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pt_keyboard_consume(
    devices: *mut keyboard::DeviceState,
    minutes: *mut keyboard::Minute,
    total: *mut u64,
    capacity_events: *mut u64,
    device: usize,
    scan: u16,
    flags: u16,
    vk: u16,
    minute: i64,
) {
    // SAFETY: adapter owns 64 device slots, 120 initialized minute rows and two
    // disjoint counters. None can be accessed concurrently with this call.
    unsafe {
        keyboard::Monitor {
            devices: slice::from_raw_parts_mut(devices, 64),
            minutes: slice::from_raw_parts_mut(minutes, 120),
            total: &mut *total,
            state_capacity_events: &mut *capacity_events,
        }
        .consume(device, scan, flags, vk, minute);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pt_keyboard_remove_device(devices: *mut keyboard::DeviceState, id: usize) {
    // SAFETY: adapter supplies exclusive access to exactly 64 initialized states.
    for state in unsafe { slice::from_raw_parts_mut(devices, 64) } {
        if state.used != 0 && state.id == id {
            *state = keyboard::DeviceState::default();
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pt_account_packet(
    header: *const u8,
    length: usize,
    wire: u32,
    mac: *const [u8; 6],
    link: i32,
    result: *mut packet::Count,
) {
    // SAFETY: a nonempty span has length readable bytes. Empty spans can have a
    // null pointer and are handled before constructing a Rust slice. mac/result
    // are separate initialized objects with matching C layout.
    unsafe {
        let bytes = if length == 0 {
            &[]
        } else {
            slice::from_raw_parts(header, length)
        };
        *result = packet::account(bytes, wire, &*mac, link);
    }
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_desktop_util(
    request: *const u8,
    len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    use std::path::Path;
    let result = (|| -> crate::models::Answer {
        // SAFETY: caller borrows valid JSON bytes for this synchronous utility call.
        let bytes = unsafe { slice::from_raw_parts(request, len) };
        let p: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let op = p["op"].as_str().ok_or("Invalid desktop util op")?;
        match op {
            "current_user_sid" => Ok(serde_json::json!(
                crate::desktop_security::current_user_sid()?
            )),
            "check_install_path" => {
                crate::desktop_security::check_install_path(Path::new(
                    p["path"].as_str().ok_or("Invalid path")?,
                ))?;
                Ok(serde_json::Value::Null)
            }
            "set_install_permissions" => {
                crate::desktop_security::set_install_permissions(
                    Path::new(p["app"].as_str().ok_or("Invalid app path")?),
                    p["sid"].as_str().ok_or("Invalid SID")?,
                    p["unlock"] == true,
                )?;
                Ok(serde_json::Value::Null)
            }
            "read_startup_run" => Ok(crate::desktop_startup::read_startup_run(
                p["root"].as_u64().unwrap_or(0) as usize,
            )),
            "set_startup_run" => {
                crate::desktop_startup::set_startup_run(
                    p["enabled"] == true,
                    Path::new(p["exe"].as_str().ok_or("Invalid exe")?),
                    Path::new(p["data"].as_str().unwrap_or("")),
                    p["root"].as_u64().unwrap_or(0) as usize,
                )?;
                Ok(serde_json::Value::Null)
            }
            "calibrate_startup_run" => Ok(serde_json::json!(
                crate::desktop_startup::calibrate_startup_run(
                    Path::new(p["exe"].as_str().ok_or("Invalid exe")?),
                    p["root"].as_u64().unwrap_or(0) as usize,
                )?
            )),
            "startup_task_xml" => Ok(serde_json::json!(crate::desktop_startup::startup_task_xml(
                p["sid"].as_str().ok_or("Invalid SID")?,
                Path::new(p["exe"].as_str().ok_or("Invalid exe")?),
                Path::new(p["data"].as_str().unwrap_or("")),
            ))),
            "read_startup_task" => Ok(crate::desktop_startup::read_startup_task()),
            "set_startup_mode" => crate::desktop_startup::set_startup_mode(
                p["mode"].as_str().ok_or("Invalid mode")?,
                Path::new(p["exe"].as_str().ok_or("Invalid exe")?),
                Path::new(p["data"].as_str().unwrap_or("")),
            ),
            "remove_startup_task" => {
                crate::desktop_startup::remove_startup_task_for_installation(
                    p["sid"].as_str().ok_or("Invalid SID")?,
                    Path::new(p["exe"].as_str().ok_or("Invalid exe")?),
                )?;
                Ok(serde_json::Value::Null)
            }
            "lower_startup_task" => {
                crate::desktop_startup::lower_startup_task_for_installation(
                    p["sid"].as_str().ok_or("Invalid SID")?,
                    Path::new(p["exe"].as_str().ok_or("Invalid exe")?),
                )?;
                Ok(serde_json::Value::Null)
            }
            "write_startup_error" => {
                crate::desktop_startup::write_startup_error(
                    p["stage"].as_str().unwrap_or(""),
                    p["error"].as_u64().unwrap_or(0) as u32,
                );
                Ok(serde_json::Value::Null)
            }
            _ => Err("Unknown desktop util op".into()),
        }
    })();
    let (ok, value) = match result {
        Ok(value) => (true, value.to_string()),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback copies borrowed result synchronously.
    unsafe { callback(ok, value.as_ptr(), value.len(), context) };
}

#[cfg(all(windows, feature = "sqlite"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_desktop_maintenance(
    request: *const u8,
    len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    let result = (|| -> crate::models::Answer {
        // SAFETY: caller borrows valid JSON bytes for this synchronous CLI call.
        let bytes = unsafe { slice::from_raw_parts(request, len) };
        let p: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let args: Vec<String> = p["args"]
            .as_array()
            .ok_or("Invalid args")?
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        let version = p["version"].as_str().unwrap_or("0.9.1");
        Ok(serde_json::json!(crate::desktop_maintenance::run(
            &args, version
        )?))
    })();
    let (ok, value) = match result {
        Ok(value) => (true, value.to_string()),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback copies borrowed result synchronously.
    unsafe { callback(ok, value.as_ptr(), value.len(), context) };
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
extern "C" fn pt_caption_new() -> *mut crate::desktop_caption::CaptionBar {
    Box::into_raw(Box::new(crate::desktop_caption::CaptionBar::default()))
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_caption_delete(bar: *mut crate::desktop_caption::CaptionBar) {
    if !bar.is_null() {
        // SAFETY: owner returns uniquely owned CaptionBar handle.
        drop(unsafe { Box::from_raw(bar) });
    }
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_caption_message(
    bar: *mut crate::desktop_caption::CaptionBar,
    msg: u32,
    wparam: usize,
    lparam: isize,
    result: *mut isize,
) -> bool {
    // SAFETY: owner calls sequentially on the UI thread; result is valid output slot.
    let (Some(bar), Some(out)) = (unsafe { bar.as_mut() }, unsafe { result.as_mut() }) else {
        return false;
    };
    if let Some(val) = bar.message(msg, wparam, lparam) {
        *out = val;
        true
    } else {
        false
    }
}

#[cfg(all(windows, feature = "native-windows"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn pt_caption_call(
    bar: *mut crate::desktop_caption::CaptionBar,
    request: *const u8,
    len: usize,
    callback: unsafe extern "C" fn(bool, *const u8, usize, *mut std::ffi::c_void),
    context: *mut std::ffi::c_void,
) {
    use std::path::Path;
    let result = (|| -> crate::models::Answer {
        // SAFETY: UI thread exclusively borrows CaptionBar and request bytes.
        let (bar, bytes) = unsafe { (bar.as_mut(), slice::from_raw_parts(request, len)) };
        let bar = bar.ok_or("CaptionBar unavailable")?;
        let p: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let op = p["op"].as_str().ok_or("Invalid caption op")?;
        match op {
            "create" => {
                bar.create(p["window"].as_u64().unwrap_or(0) as usize);
                Ok(bar.state())
            }
            "theme" => {
                bar.theme(p["setting"].as_str().unwrap_or("system"));
                Ok(bar.state())
            }
            "state" => Ok(bar.state()),
            "consume_changed" => Ok(serde_json::json!(bar.consume_changed())),
            "caption_point" => {
                let (x, y) = bar.caption_point();
                Ok(serde_json::json!([x, y]))
            }
            "maximize_point" => {
                let (x, y) = bar.maximize_point();
                Ok(serde_json::json!([x, y]))
            }
            "capture_frame" => Ok(serde_json::json!(bar.capture_frame(
                Path::new(p["page"].as_str().unwrap_or("")),
                Path::new(p["output"].as_str().unwrap_or("")),
            ))),
            _ => Err("Unknown caption op".into()),
        }
    })();
    let (ok, value) = match result {
        Ok(value) => (true, value.to_string()),
        Err(error) => (false, error),
    };
    // SAFETY: noexcept callback copies borrowed result synchronously.
    unsafe { callback(ok, value.as_ptr(), value.len(), context) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn desktop_abi_layout() {
        // Matched by static_asserts in rust_core.hpp, including every field.
        assert_eq!(size_of::<mouse::Counts>(), 128);
        assert_eq!(align_of::<mouse::Counts>(), 8);
        assert_eq!(offset_of!(mouse::Counts, clicks), 0);
        assert_eq!(offset_of!(mouse::Counts, temporal_double_clicks), 40);
        assert_eq!(offset_of!(mouse::Counts, wheel_up_events), 80);
        assert_eq!(offset_of!(mouse::Counts, wheel_down_events), 88);
        assert_eq!(offset_of!(mouse::Counts, wheel_up_delta), 96);
        assert_eq!(offset_of!(mouse::Counts, wheel_down_delta), 104);
        assert_eq!(offset_of!(mouse::Counts, horizontal_events), 112);
        assert_eq!(offset_of!(mouse::Counts, horizontal_delta), 120);
        assert_eq!(size_of::<mouse::Minute>(), 648);
        assert_eq!(offset_of!(mouse::Minute, sources), 8);
        assert_eq!(size_of::<mouse::Sample>(), 40);
        assert_eq!(offset_of!(mouse::Sample, device), 0);
        assert_eq!(offset_of!(mouse::Sample, monotonic_ms), 8);
        assert_eq!(offset_of!(mouse::Sample, utc_minute), 16);
        assert_eq!(offset_of!(mouse::Sample, flags), 24);
        assert_eq!(offset_of!(mouse::Sample, wheel_delta), 26);
        assert_eq!(offset_of!(mouse::Sample, source), 32);
        assert_eq!(size_of::<mouse::Diagnostics>(), 40);
        assert_eq!(offset_of!(mouse::Diagnostics, state_capacity_events), 8);
        assert_eq!(offset_of!(mouse::Diagnostics, duplicate_downs), 16);
        assert_eq!(offset_of!(mouse::Diagnostics, expired_bucket_events), 24);
        assert_eq!(offset_of!(mouse::Diagnostics, invalid_samples), 32);
        assert_eq!(size_of::<mouse::ButtonState>(), 16);
        assert_eq!(offset_of!(mouse::ButtonState, candidate), 1);
        assert_eq!(offset_of!(mouse::ButtonState, released), 2);
        assert_eq!(offset_of!(mouse::ButtonState, first_down_ms), 8);
        assert_eq!(size_of::<mouse::DeviceState>(), 104);
        assert_eq!(offset_of!(mouse::DeviceState, device), 8);
        assert_eq!(offset_of!(mouse::DeviceState, source), 16);
        assert_eq!(offset_of!(mouse::DeviceState, buttons), 24);
        assert_eq!(size_of::<keyboard::Minute>(), 12296);
        assert_eq!(size_of::<crate::input_state::MouseView>(), 40);
        assert_eq!(offset_of!(crate::input_state::MouseView, lifetime), 16);
        assert_eq!(offset_of!(crate::input_state::MouseView, latest), 32);
        assert_eq!(size_of::<crate::input_state::KeyboardView>(), 32);
        assert_eq!(offset_of!(crate::input_state::KeyboardView, total), 16);
        assert_eq!(
            offset_of!(crate::input_state::KeyboardView, capacity_events),
            24
        );
        assert_eq!(offset_of!(keyboard::Minute, presses), 8);
        #[cfg(all(windows, feature = "native-windows"))]
        {
            assert_eq!(size_of::<crate::raw_input_native::Metrics>(), 352);
            assert_eq!(
                offset_of!(crate::raw_input_native::Metrics, callback_histogram),
                80
            );
            assert_eq!(
                offset_of!(crate::raw_input_native::Metrics, queue_delay_histogram),
                176
            );
            assert_eq!(
                offset_of!(crate::raw_input_native::Metrics, private_start),
                264
            );
            assert_eq!(
                offset_of!(crate::raw_input_native::Metrics, start_utc_ms),
                336
            );
        }
        assert_eq!(offset_of!(keyboard::Minute, repeats), 6152);
        assert_eq!(size_of::<keyboard::DeviceState>(), 784);
        assert_eq!(offset_of!(keyboard::DeviceState, used), 8);
        assert_eq!(offset_of!(keyboard::DeviceState, held), 9);
        assert_eq!(size_of::<packet::Count>(), 20);
        assert_eq!(align_of::<packet::Count>(), 4);
        assert_eq!(offset_of!(packet::Count, family), 4);
        assert_eq!(offset_of!(packet::Count, upload), 8);
        assert_eq!(offset_of!(packet::Count, ip_bytes), 12);
        assert_eq!(offset_of!(packet::Count, header_offset), 16);
    }
}
