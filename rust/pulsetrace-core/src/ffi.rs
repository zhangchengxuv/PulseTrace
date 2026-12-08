//! The only unsafe module. All buffers are borrowed, initialized, aligned,
//! disjoint and exclusively held by the synchronous C++ input-thread adapter.
//! No Rust references, allocations, strings or exceptions cross the C ABI.
use crate::{keyboard, mouse, packet};
use std::slice;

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
