#include "input_snapshot_oracle.hpp"
namespace pulsetrace_input_reference {
Json row(std::int64_t minute,const char* module,std::string metric,std::uint64_t value){return {{"minute",minute},{"module",module},{"metric",std::move(metric)},{"value",value}};}
void SnapshotOracle::on_tick(const MouseMonitor &mouse) noexcept {
    try {
        Json rows = Json::array();
        const auto minute = clock_ms() / 60000;
        const auto now = clock_ms();
        if (capture_enabled() && last_coverage_ms_ > 0 && now > last_coverage_ms_ &&
            now - last_coverage_ms_ < 5000) {
            auto begin = last_coverage_ms_;
            while (begin < now) {
                auto end = std::min(now, (begin / 60000 + 1) * 60000);
                coverage_[begin / 60000] += static_cast<std::uint64_t>(end - begin);
                begin = end;
            }
        }
        last_coverage_ms_ = now;
        for (auto it = coverage_.begin(); it != coverage_.end();)
            if (it->first < minute - 119)
                it = coverage_.erase(it);
            else {
                rows.push_back(row(it->first, "coverage", "observed_ms", it->second));
                ++it;
            }
        for (const auto &m : mouse.query(std::max<std::int64_t>(0, minute - 119), minute + 1)) {
            for (std::size_t i = 0; i < source_count; ++i)
                if (m.sources[i].total_clicks())
                    rows.push_back(row(m.utc_minute, "mouse",
                                       std::string("source/") + source_names[i] + "/clicks",
                                       m.sources[i].total_clicks()));
            const auto c = m.total();
            for (std::size_t b = 0; b < 5; ++b) {
                if (c.clicks[b])
                    rows.push_back(row(m.utc_minute, "mouse", button_names[b], c.clicks[b]));
                if (c.temporal_double_clicks[b])
                    rows.push_back(row(m.utc_minute, "mouse", std::string("double/") + button_names[b],
                                       c.temporal_double_clicks[b]));
            }
            for (const auto &[name, value] : std::initializer_list<std::pair<const char *, std::uint64_t>>{
                     {"wheel_up_events", c.wheel_up_events},
                     {"wheel_down_events", c.wheel_down_events},
                     {"wheel_up_delta", c.wheel_up_delta},
                     {"wheel_down_delta", c.wheel_down_delta},
                     {"horizontal_events", c.horizontal_events}})
                if (value)
                    rows.push_back(row(m.utc_minute, "mouse", name, value));
            if (c.horizontal_events)
                rows.push_back({{"minute", m.utc_minute},
                                {"module", "mouse"},
                                {"metric", "horizontal_delta"},
                                {"value", c.horizontal_delta}});
        }
        for (const auto &k : keyboard_.minutes())
            if (k.minute >= minute - 119)
                for (std::size_t i = 0; i < key_slots; ++i) {
                    if (k.presses[i])
                        rows.push_back(row(k.minute, "keyboard", std::to_string(i), k.presses[i]));
                    if (k.repeats[i])
                        rows.push_back(row(k.minute, "repeat", std::to_string(i), k.repeats[i]));
                }
        MouseCounts lifetime;
        for (const auto &s : mouse.lifetime())
            lifetime += s;
        std::lock_guard lock(mutex_);
        // Preserve unhanded buckets even if the next snapshot follows a long suspend
        // and has already expired them from the monitor's rolling memory window.
        for(const auto &r:rows)input_pending_[Json::array({r["minute"],r["module"],r["metric"]}).dump()]=r;
        input_rows_ = std::move(rows);
        state_["mouse_clicks_session"] = lifetime.total_clicks();
        state_["keyboard_presses_session"] = keyboard_.total();
        state_["keyboard_state_capacity_events"] = keyboard_.state_capacity_events();
        state_["heartbeat_ms"] = clock_ms();
        state_["mouse_diagnostics"] = {{"duplicate_downs", mouse.diagnostics().duplicate_downs},
                                       {"state_capacity_events", mouse.diagnostics().state_capacity_events}};
    } catch (const std::exception &e) {
        disable_capture();
        std::lock_guard lock(mutex_);
        state_["input_error"] = e.what();
    }
}

}
