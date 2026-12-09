#pragma once
#include "pulsetrace/database.hpp"
#include "pulsetrace/app_usage.hpp"
#include "pulsetrace/music.hpp"
#include "pulsetrace/keyboard_monitor.hpp"
#include "pulsetrace/network_monitor.hpp"
#include "pulsetrace/monthly_traffic.hpp"
#include "pulsetrace/raw_input_host.hpp"
#include "pulsetrace/traffic_rankings.hpp"
#include <chrono>
#include <filesystem>
#include <functional>
namespace pulsetrace {
class CoreService final : public InputCallbacks {
  public:
    explicit CoreService(std::filesystem::path data);
    ~CoreService();
    CoreService(const CoreService &) = delete;
    CoreService &operator=(const CoreService &) = delete;
    void start();
    void stop();
    Json status() const;
    Json zen_sample() const;
    Json campus_portal_context() const;
    bool prepare_stop();
    void cancel_stop() noexcept;
    bool flush_now(std::chrono::milliseconds timeout = std::chrono::seconds(5));
    void on_flush_requested() noexcept override;
    void request(Json request, std::function<void(Json)> reply);
    void save_campus_snapshot(Json snapshot, std::function<void(Json)> reply);
    bool capture_enabled() const noexcept override;
    void on_ready(HWND window) noexcept override;
    void on_keyboard(std::uintptr_t device, USHORT scan, USHORT flags, USHORT vk,
                     std::int64_t minute) noexcept override;
    void on_tick(const MouseMonitor &mouse) noexcept override;
    void on_reset() noexcept override;
    void on_input_metrics(std::uint64_t mouse, std::uint64_t keyboard,
                          std::uint64_t errors) noexcept override;
    void on_device_removed(std::uintptr_t device) noexcept override;
    void on_session_locked(bool locked) noexcept override;
    void on_power_suspended(bool suspended) noexcept override;
    void on_registration_error(unsigned long error) noexcept override;
    void on_session_status(bool registered, unsigned long error) noexcept override;

  private:
    void *handle_{};
};
} // namespace pulsetrace
