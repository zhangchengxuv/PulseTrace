#pragma once
#include <array>
#include <cstdint>

namespace pulsetrace::rust {
// Fixed C layout shared with Rust. Used/held flags are bytes, not language bools.
struct MouseButtonState {
    std::uint8_t down{}, candidate{}, released{};
    std::uint64_t first_down_ms{};
};
struct MouseDeviceState {
    std::uint8_t used{};
    std::uintptr_t device{}, source{};
    std::array<MouseButtonState, 5> buttons{};
};
struct KeyboardDeviceState {
    std::uintptr_t id{};
    std::uint8_t used{};
    std::array<std::uint8_t, 768> held{};
};
}
