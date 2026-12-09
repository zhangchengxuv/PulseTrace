#include "pulsetrace/app_usage.hpp"
namespace pulsetrace {
void UsageTimeline::observe(const UsageObservation& s,unsigned idle_seconds){
 model_.call("observe",{{"sample",{{"tick",s.tick},{"last_input",s.last_input},{"utc_ms",s.utc_ms},
  {"identity",s.identity},{"name",s.name},{"path",s.path},{"valid",s.valid}}},{"idle_seconds",idle_seconds}});
}
void UsageTimeline::reset(){model_.call("reset");}
void UsageTimeline::clear(){model_.call("clear");}
Json UsageTimeline::rows()const{return model_.call("rows");}
std::uint64_t UsageTimeline::gaps()const{return model_.counter();}
void UsageTimeline::persisted_before(std::int64_t minute){model_.call("persisted_before",{{"minute",minute}});}
struct AppUsageMonitor::Impl {rust::Model model{20};};
AppUsageMonitor::AppUsageMonitor():impl_(std::make_unique<Impl>()){}
AppUsageMonitor::~AppUsageMonitor(){stop();}
void AppUsageMonitor::stop(){impl_->model.call("stop");}
void AppUsageMonitor::configure(const Json& config,bool monitoring){impl_->model.call("configure",{{"config",config},{"monitoring",monitoring}});}
void AppUsageMonitor::clear(){impl_->model.call("clear");}
void AppUsageMonitor::persisted_before(std::int64_t minute){impl_->model.call("persisted_before",{{"minute",minute}});}
Json AppUsageMonitor::rows()const{return impl_->model.call("rows");}
Json AppUsageMonitor::status()const{return impl_->model.call("status");}
}
