#pragma once
#include "pulsetrace/core_service.hpp"
namespace pulsetrace_input_reference {
using namespace pulsetrace;
struct SnapshotOracle {
 KeyboardMonitor keyboard_;std::map<std::int64_t,std::uint64_t> coverage_;std::int64_t last_coverage_ms_{},clock{};
 std::mutex mutex_;Json input_rows_=Json::array(),state_=Json::object();std::map<std::string,Json> input_pending_;bool active{};
 bool capture_enabled()const{return active;}void disable_capture(){active=false;}std::int64_t clock_ms()const{return clock;}
 void on_tick(const MouseMonitor&)noexcept;
};
}
