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
    : state_(0,retained_minutes,double_click_ms) {}
void MouseMonitor::reset_pairing() noexcept { state_.command(0); }
void MouseMonitor::set_double_click_ms(std::uint32_t value) noexcept {
    state_.command(1,value);
}
void MouseMonitor::remove_device(std::uintptr_t device) noexcept {
    state_.command(2,device);
}
void MouseMonitor::consume(const MouseSample& sample) noexcept {
    pt_mouse_state_consume(state_.handle(),&sample);
}
std::vector<MinuteAggregate> MouseMonitor::query(std::int64_t from, std::int64_t to, Resolution resolution) const {
    const auto width = static_cast<std::int64_t>(resolution);
    if (from < 0 || to <= from || (width != 1 && width != 60 && width != 1440))
        throw std::invalid_argument("query needs a nonempty half-open UTC minute range and valid resolution");
    const auto data=view();
    const auto capacity = pt_mouse_query(data.minutes, data.capacity, data.latest,
                                         from, to, width, nullptr, 0);
    if (capacity == 0) return {};
    std::vector<MinuteAggregate> output(capacity);
    output.resize(pt_mouse_query(data.minutes, data.capacity, data.latest,
                                 from, to, width, output.data(), output.size()));
    return output;
}
}
