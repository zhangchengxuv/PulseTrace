#include "pulsetrace/rust_core.hpp"
namespace pulsetrace {
void KeyboardMonitor::consume(std::uintptr_t device, std::uint16_t scan, std::uint16_t flags,
                              std::uint16_t vk, std::int64_t minute) noexcept {
    pt_keyboard_state_consume(state_.handle(),device,scan,flags,vk,minute);
}
void KeyboardMonitor::remove_device(std::uintptr_t id) noexcept {
    state_.command(2,id);
}
}
