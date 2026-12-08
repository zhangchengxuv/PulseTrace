//! C ABI boundary: synchronous buffers are borrowed, initialized, aligned and
//! disjoint. Opaque business handles are allocated, cloned and freed by Rust;
//! response bytes are borrowed by a noexcept callback. No Rust references,
//! allocator ownership or exceptions cross into C++.
use crate::{keyboard, mouse, packet};
use std::slice;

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
        // SAFETY: adapter lends length readable bytes and exclusive access to a
        // live model. Neither reference is retained or used after the callback.
        let (model, input) = unsafe { (model.as_mut(), slice::from_raw_parts(bytes, length)) };
        let model = model.ok_or("Rust model unavailable")?;
        let request: serde_json::Value =
            serde_json::from_slice(input).map_err(|e| e.to_string())?;
        let operation = request["operation"]
            .as_str()
            .ok_or("Invalid model operation")?;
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
        assert_eq!(offset_of!(keyboard::Minute, presses), 8);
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
