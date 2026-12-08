#pragma once
#include "pulsetrace/json.hpp"
#include "pulsetrace/rust_json.hpp"
#include <map>
#include <memory>
#include <string>
#include <vector>
namespace pulsetrace {
struct MusicObservation {
    std::string session,player,title,artist,album;
    int track{};
    std::int64_t position_ms{-1},duration_ms{-1};
    bool playing{};
};
std::string music_identity(const MusicObservation &song);
std::string music_player(std::string source);
// Only aggregated minutes leave this state machine; observations remain in memory.
class MusicTimeline {
 public:
    void observe(const std::vector<MusicObservation>&,std::uint64_t tick,std::int64_t utc_ms,unsigned threshold);
    void reset();
    void clear();
    Json rows()const;
    void persisted_before(std::int64_t minute);
 private:
    rust::Model model_{2};
};
class MusicMonitor {
 public:
    MusicMonitor();~MusicMonitor();
    void configure(const Json&,bool monitoring);
    void invalidate() noexcept;
    void stop();void clear();
    Json rows()const;Json status()const;
    void persisted_before(std::int64_t minute);
 private:
    struct Impl;std::unique_ptr<Impl> impl_;
};
}
