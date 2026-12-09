#pragma once
#include <array>
#include <cstdint>
#include <vector>
#include <span>
#include "pulsetrace/rust_state.hpp"
namespace pulsetrace {
inline constexpr std::size_t key_slots = 768;
struct KeyboardMinute {
    std::int64_t minute{-1};
    std::array<std::uint64_t, key_slots> presses{}, repeats{};
};
struct KeyboardStateView{const KeyboardMinute* minutes{};std::size_t capacity{};std::uint64_t total{},capacity_events{};};
extern "C" void pt_keyboard_state_view(const void*,KeyboardStateView*)noexcept;
extern "C" void pt_keyboard_state_consume(void*,std::uintptr_t,std::uint16_t,std::uint16_t,std::uint16_t,std::int64_t)noexcept;
class KeyboardMonitor {
  public:
    KeyboardMonitor() : state_(1,120,0) {}
    void consume(std::uintptr_t device, std::uint16_t scan, std::uint16_t flags, std::uint16_t vk,
                 std::int64_t minute) noexcept;
    void reset_state() noexcept { state_.command(0); }
    void remove_device(std::uintptr_t id) noexcept;
    // Borrowed until the next mutation; no copy/allocation on snapshot reads.
    std::span<const KeyboardMinute> minutes() const noexcept {const auto data=view();return {data.minutes,data.capacity};}
    std::uint64_t total() const noexcept { return view().total; }
    std::uint64_t state_capacity_events() const noexcept { return view().capacity_events; }
    void* native_handle()const noexcept{return state_.handle();}

  private:
    KeyboardStateView view()const noexcept{KeyboardStateView result;pt_keyboard_state_view(state_.handle(),&result);return result;}
    rust::InputState state_;
};
} // namespace pulsetrace
