#pragma once
#include "pulsetrace/json.hpp"
#include "pulsetrace/rust_json.hpp"
#include <cstdint>
#include <map>
#include <memory>
#include <string>
#include <limits>
namespace pulsetrace {
// Transient observations are never persisted. Only minute aggregates leave this module.
struct UsageObservation {
    std::uint64_t tick{},last_input{};
    std::int64_t utc_ms{};
    std::string identity,name,path;
    bool valid{};
};
class UsageTimeline {
 public:
    void observe(const UsageObservation &sample,unsigned idle_seconds);
    void reset();
    void clear();
    Json rows() const;
    void persisted_before(std::int64_t minute);
    std::uint64_t gaps()const;
 private:
    rust::Model model_{1};
};
class AppUsageMonitor {
 public:
    AppUsageMonitor();~AppUsageMonitor();
    void configure(const Json &config,bool monitoring);
    void stop();void clear();
    Json rows()const;Json status()const;
    void persisted_before(std::int64_t minute);
 private:
    struct Impl;std::unique_ptr<Impl> impl_;
};
}
