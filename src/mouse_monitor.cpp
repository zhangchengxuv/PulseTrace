#include "pulsetrace/rust_core.hpp"
#include <stdexcept>

namespace pulsetrace {
MouseCounts& MouseCounts::operator+=(const MouseCounts& o) noexcept {
    for (std::size_t i = 0; i < 5; ++i) {
        clicks[i] += o.clicks[i]; temporal_double_clicks[i] += o.temporal_double_clicks[i];
    }
    wheel_up_events += o.wheel_up_events; wheel_down_events += o.wheel_down_events;
    wheel_up_delta += o.wheel_up_delta; wheel_down_delta += o.wheel_down_delta;
    horizontal_events += o.horizontal_events; horizontal_delta += o.horizontal_delta;
    return *this;
}
std::uint64_t MouseCounts::total_clicks() const noexcept {
    std::uint64_t count{}; for (auto n : clicks) count += n; return count;
}
std::int64_t MouseCounts::wheel_net_delta() const noexcept {
    return static_cast<std::int64_t>(wheel_up_delta) - static_cast<std::int64_t>(wheel_down_delta);
}
MouseCounts MinuteAggregate::total() const noexcept {
    MouseCounts counts; for (const auto& source : sources) counts += source; return counts;
}
MouseMonitor::MouseMonitor(std::size_t retained_minutes, std::uint32_t double_click_ms)
    : double_click_ms_(double_click_ms) {
    if (retained_minutes == 0 || retained_minutes > 10080) throw std::invalid_argument("retention must be 1..10080 minutes");
    minutes_.resize(retained_minutes);
}
void MouseMonitor::reset_pairing() noexcept { devices_ = {}; }
void MouseMonitor::set_double_click_ms(std::uint32_t value) noexcept {
    double_click_ms_ = value; reset_pairing();
}
void MouseMonitor::remove_device(std::uintptr_t device) noexcept {
    pt_mouse_remove_device(devices_.data(), device);
}
void MouseMonitor::consume(const MouseSample& sample) noexcept {
    pt_mouse_consume(devices_.data(), minutes_.data(), minutes_.size(), &lifetime_,
                     &diagnostics_, &latest_minute_, double_click_ms_, &sample);
}
std::vector<MinuteAggregate> MouseMonitor::query(std::int64_t from, std::int64_t to, Resolution resolution) const {
    const auto width = static_cast<std::int64_t>(resolution);
    if (from < 0 || to <= from || (width != 1 && width != 60 && width != 1440))
        throw std::invalid_argument("query needs a nonempty half-open UTC minute range and valid resolution");
    const auto capacity = pt_mouse_query(minutes_.data(), minutes_.size(), latest_minute_,
                                         from, to, width, nullptr, 0);
    if (capacity == 0) return {};
    std::vector<MinuteAggregate> output(capacity);
    output.resize(pt_mouse_query(minutes_.data(), minutes_.size(), latest_minute_,
                                 from, to, width, output.data(), output.size()));
    return output;
}
}
