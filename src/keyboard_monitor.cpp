#include "pulsetrace/rust_core.hpp"
namespace pulsetrace {
void KeyboardMonitor::consume(std::uintptr_t device, std::uint16_t scan, std::uint16_t flags,
                              std::uint16_t vk, std::int64_t minute) noexcept {
    pt_keyboard_consume(devices_.data(), minutes_.data(), &total_, &state_capacity_events_,
                        device, scan, flags, vk, minute);
}
void KeyboardMonitor::remove_device(std::uintptr_t id) noexcept {
    pt_keyboard_remove_device(devices_.data(), id);
}
}
