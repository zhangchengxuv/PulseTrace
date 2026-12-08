#pragma once
#include "pulsetrace/json.hpp"
#include <array>
#include <atomic>
#include <cstdint>
#include <memory>
#include <new>
namespace pulsetrace {
namespace rust {
extern "C" {
void* pt_capture_window_new() noexcept;
void pt_capture_window_delete(void*) noexcept;
std::int64_t pt_capture_window_load(const void*,std::size_t) noexcept;
void pt_capture_window_store(const void*,std::size_t,std::int64_t) noexcept;
bool pt_capture_window_compare(const void*,std::size_t,std::int64_t*,std::int64_t) noexcept;
}
}
struct CaptureWindow {
  private:
    void* handle_;
  public:
    class Value {
        void* owner_;std::size_t index_;
      public:
        Value(void* owner,std::size_t index) noexcept:owner_(owner),index_(index){}
        Value(const Value&)=delete;
        Value& operator=(const Value&)=delete;
        void store(std::int64_t value) noexcept{rust::pt_capture_window_store(owner_,index_,value);}
        std::int64_t load()const noexcept{return rust::pt_capture_window_load(owner_,index_);}
        bool compare_exchange_strong(std::int64_t& expected,std::int64_t value)noexcept{return rust::pt_capture_window_compare(owner_,index_,&expected,value);}
        Value& operator=(std::int64_t value)noexcept{store(value);return *this;}
    };
    Value start,stop;
    CaptureWindow():handle_(rust::pt_capture_window_new()),start(handle_,0),stop(handle_,1){if(!handle_)throw std::bad_alloc();}
    ~CaptureWindow(){rust::pt_capture_window_delete(handle_);}
    CaptureWindow(const CaptureWindow&)=delete;
    CaptureWindow& operator=(const CaptureWindow&)=delete;
    void* native_handle()const noexcept{return handle_;}
};
std::int64_t capture_clock() noexcept;
class NdisCapture {
  public:
    explicit NdisCapture(CaptureWindow *window = nullptr);
    ~NdisCapture();
    void configure(bool enabled, unsigned index, std::uint64_t luid, const std::array<std::uint8_t, 6> &mac);
    Json snapshot(std::int64_t minute, Json &rows);

  private:
    struct Impl;
    std::unique_ptr<Impl> p_;
};
} // namespace pulsetrace
