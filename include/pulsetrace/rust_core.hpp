#pragma once
#include "pulsetrace/keyboard_monitor.hpp"
#include "pulsetrace/mouse_monitor.hpp"
#include "pulsetrace/packet_accounting.hpp"
#include <cstddef>
#include <type_traits>

namespace pulsetrace {
// Synchronous borrow only: all pointers must be aligned, initialized, disjoint
// and live throughout the call. Each mutable buffer has a single thread owner.
// Device buffers have 64 entries; keyboard minute buffers have 120 entries;
// mouse minute buffers have capacity entries (1..10080). An output capacity of
// zero measures required output storage without dereferencing output.
extern "C" {
void pt_mouse_consume(rust::MouseDeviceState*, MinuteAggregate*, std::size_t capacity,
                      std::array<MouseCounts, source_count>*, MouseDiagnostics*,
                      std::int64_t* latest, std::uint32_t timeout, const MouseSample*) noexcept;
void pt_mouse_remove_device(rust::MouseDeviceState*, std::uintptr_t id) noexcept;
std::size_t pt_mouse_query(const MinuteAggregate*, std::size_t capacity, std::int64_t latest,
                          std::int64_t from, std::int64_t to, std::int64_t width,
                          MinuteAggregate* output, std::size_t output_capacity) noexcept;
void pt_keyboard_consume(rust::KeyboardDeviceState*, KeyboardMinute*, std::uint64_t* total,
                         std::uint64_t* capacity_events, std::uintptr_t device,
                         std::uint16_t scan, std::uint16_t flags, std::uint16_t vk,
                         std::int64_t minute) noexcept;
void pt_keyboard_remove_device(rust::KeyboardDeviceState*, std::uintptr_t id) noexcept;
void pt_account_packet(const std::uint8_t*, std::size_t length, std::uint32_t wire,
                       const std::array<std::uint8_t, 6>*, int link, PacketCount*) noexcept;
}

// Keep ABI drift a compile error on both sides (see Rust desktop_abi_layout).
static_assert(sizeof(std::uintptr_t) == 8, "Rust desktop core currently supports Windows x64");
static_assert(source_count == 5 && key_slots == 768);
static_assert(static_cast<std::size_t>(Source::DeviceReported) == 0 &&
              static_cast<std::size_t>(Source::NoDevice) == 1 &&
              static_cast<std::size_t>(Source::Injected) == 2 &&
              static_cast<std::size_t>(Source::Touchpad) == 3 &&
              static_cast<std::size_t>(Source::Unknown) == 4);
static_assert(static_cast<int>(PacketResult::accepted) == 0 &&
              static_cast<int>(PacketResult::non_ip) == 1 &&
              static_cast<int>(PacketResult::truncated) == 2 &&
              static_cast<int>(PacketResult::malformed) == 3 &&
              static_cast<int>(PacketResult::unknown_direction) == 4 &&
              static_cast<int>(PacketResult::unsupported_link) == 5 &&
              static_cast<int>(PacketResult::unsupported_jumbogram) == 6 &&
              static_cast<int>(PacketResult::offload_suspected) == 7);
#define PT_LAYOUT(Type, Size, Align) static_assert(std::is_standard_layout_v<Type> && \
    std::is_trivially_copyable_v<Type> && sizeof(Type) == Size && alignof(Type) == Align)
#define PT_OFFSET(Type, Field, Offset) static_assert(offsetof(Type, Field) == Offset)
PT_LAYOUT(MouseCounts, 128, 8);
PT_OFFSET(MouseCounts, clicks, 0);
PT_OFFSET(MouseCounts, temporal_double_clicks, 40);
PT_OFFSET(MouseCounts, wheel_up_events, 80);
PT_OFFSET(MouseCounts, wheel_down_events, 88);
PT_OFFSET(MouseCounts, wheel_up_delta, 96);
PT_OFFSET(MouseCounts, wheel_down_delta, 104);
PT_OFFSET(MouseCounts, horizontal_events, 112);
PT_OFFSET(MouseCounts, horizontal_delta, 120);
PT_LAYOUT(MinuteAggregate, 648, 8);
PT_OFFSET(MinuteAggregate, utc_minute, 0);
PT_OFFSET(MinuteAggregate, sources, 8);
PT_LAYOUT(MouseSample, 40, 8);
static_assert(sizeof(Source) == sizeof(std::uintptr_t));
PT_OFFSET(MouseSample, device, 0);
PT_OFFSET(MouseSample, monotonic_ms, 8);
PT_OFFSET(MouseSample, utc_minute, 16);
PT_OFFSET(MouseSample, flags, 24);
PT_OFFSET(MouseSample, wheel_delta, 26);
PT_OFFSET(MouseSample, source, 32);
PT_LAYOUT(MouseDiagnostics, 40, 8);
PT_OFFSET(MouseDiagnostics, samples, 0);
PT_OFFSET(MouseDiagnostics, state_capacity_events, 8);
PT_OFFSET(MouseDiagnostics, duplicate_downs, 16);
PT_OFFSET(MouseDiagnostics, expired_bucket_events, 24);
PT_OFFSET(MouseDiagnostics, invalid_samples, 32);
PT_LAYOUT(rust::MouseButtonState, 16, 8);
PT_OFFSET(rust::MouseButtonState, down, 0);
PT_OFFSET(rust::MouseButtonState, candidate, 1);
PT_OFFSET(rust::MouseButtonState, released, 2);
PT_OFFSET(rust::MouseButtonState, first_down_ms, 8);
PT_LAYOUT(rust::MouseDeviceState, 104, 8);
PT_OFFSET(rust::MouseDeviceState, used, 0);
PT_OFFSET(rust::MouseDeviceState, device, 8);
PT_OFFSET(rust::MouseDeviceState, source, 16);
PT_OFFSET(rust::MouseDeviceState, buttons, 24);
PT_LAYOUT(KeyboardMinute, 12296, 8);
PT_LAYOUT(MouseStateView,40,8);
PT_OFFSET(MouseStateView,minutes,0);
PT_OFFSET(MouseStateView,capacity,8);
PT_OFFSET(MouseStateView,lifetime,16);
PT_OFFSET(MouseStateView,diagnostics,24);
PT_OFFSET(MouseStateView,latest,32);
PT_LAYOUT(KeyboardStateView,32,8);
PT_OFFSET(KeyboardStateView,minutes,0);
PT_OFFSET(KeyboardStateView,capacity,8);
PT_OFFSET(KeyboardStateView,total,16);
PT_OFFSET(KeyboardStateView,capacity_events,24);
PT_OFFSET(KeyboardMinute, minute, 0);
PT_OFFSET(KeyboardMinute, presses, 8);
PT_OFFSET(KeyboardMinute, repeats, 6152);
PT_LAYOUT(rust::KeyboardDeviceState, 784, 8);
PT_OFFSET(rust::KeyboardDeviceState, id, 0);
PT_OFFSET(rust::KeyboardDeviceState, used, 8);
PT_OFFSET(rust::KeyboardDeviceState, held, 9);
PT_LAYOUT(PacketCount, 20, 4);
static_assert(sizeof(PacketResult) == 4 && sizeof(unsigned) == 4 && sizeof(int) == 4 && sizeof(bool) == 1);
PT_OFFSET(PacketCount, result, 0);
PT_OFFSET(PacketCount, family, 4);
PT_OFFSET(PacketCount, upload, 8);
PT_OFFSET(PacketCount, ip_bytes, 12);
PT_OFFSET(PacketCount, header_offset, 16);
#undef PT_OFFSET
#undef PT_LAYOUT
}
