#pragma once
#include <array>
#include <cstdint>
#include <cstddef>
#include <utility>
#include <stdexcept>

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
extern "C" {
void* pt_input_state_new(std::uint32_t,std::size_t,std::uint32_t) noexcept;
void* pt_input_state_clone(const void*) noexcept;
void pt_input_state_delete(void*) noexcept;
void pt_input_state_command(void*,std::uint32_t,std::uint64_t) noexcept;
}
class InputState {
 public:
    InputState(std::uint32_t kind,std::size_t capacity,std::uint32_t timeout):handle_(pt_input_state_new(kind,capacity,timeout)){
        if(!handle_)throw std::invalid_argument("retention must be 1..10080 minutes");
    }
    InputState(const InputState& other):handle_(pt_input_state_clone(other.handle_)){
        if(!handle_)throw std::runtime_error("Rust input state unavailable");
    }
    InputState(InputState&& other)noexcept:handle_(std::exchange(other.handle_,nullptr)){}
    InputState& operator=(InputState other)noexcept{std::swap(handle_,other.handle_);return *this;}
    ~InputState(){pt_input_state_delete(handle_);}
    void* handle()const noexcept{return handle_;}
    void command(std::uint32_t operation,std::uint64_t value=0)noexcept{pt_input_state_command(handle_,operation,value);}
 private:void* handle_{};
};
}
