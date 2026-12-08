#pragma once
#include "pulsetrace/json.hpp"
#include "pulsetrace/ndis_capture.hpp"
#include "pulsetrace/rust_json.hpp"
#include <cstdint>
#include <map>
#include <string>
namespace pulsetrace {
struct NetworkSample {
    Json status;
    Json rows = Json::array(), events = Json::array();
};
class NetworkMonitor {
  public:
    explicit NetworkMonitor(CaptureWindow *window = nullptr);
    ~NetworkMonitor();
    NetworkMonitor(NetworkMonitor &&) noexcept;
    NetworkMonitor &operator=(NetworkMonitor &&) noexcept;
    void reset_baseline();
    NetworkSample sample(std::int64_t minute, bool enabled, const std::string &selected);

  private:
    rust::Model model_{15};
    std::unique_ptr<NdisCapture> capture_;
};
} // namespace pulsetrace
