#pragma once
#include <cstdint>
#include <limits>
#include <span>
#include <string>
#include "pulsetrace/rust_json.hpp"
namespace pulsetrace {
struct NetworkCandidate {
    std::string id;
    bool up{}, physical{};
    std::uint64_t default_cost{std::numeric_limits<std::uint64_t>::max()};
};
// Prefer a routed physical adapter; retain the current adapter for equal costs.
inline std::string select_network_interface(std::span<const NetworkCandidate> candidates,
                                            const std::string &selected,
                                            const std::string &previous) {
    Json rows=Json::array();
    for(const auto& candidate:candidates)rows.push_back({{"id",candidate.id},{"up",candidate.up},{"physical",candidate.physical},{"default_cost",candidate.default_cost}});
    return rust::Model(15).call("select",{{"candidates",std::move(rows)},{"selected",selected},{"previous",previous}}).get<std::string>();
}
} // namespace pulsetrace
