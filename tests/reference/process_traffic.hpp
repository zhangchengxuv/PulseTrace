#pragma once
#include "pulsetrace/traffic_rankings.hpp"
namespace pulsetrace_process_reference {
using pulsetrace::Json;using pulsetrace::RankingAccumulator;
class ProcessTrafficCapture {
public:
 ProcessTrafficCapture();~ProcessTrafficCapture();
 void configure(bool);void gate(bool)noexcept;Json drain(RankingAccumulator&);
 Json replay(const Json&);
private:struct Impl;std::unique_ptr<Impl> p_;
};
}
