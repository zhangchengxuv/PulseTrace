#include "pulsetrace/traffic_rankings.hpp"
namespace pulsetrace {
namespace {
extern "C" const void* pt_process_gate_target(const void*) noexcept;
extern "C" void pt_process_gate(const void*,bool) noexcept;
}
struct ProcessTrafficCapture::Impl {
 rust::Model model{19};const void* gate=pt_process_gate_target(model.native_handle());
};
ProcessTrafficCapture::ProcessTrafficCapture():p_(std::make_unique<Impl>()){}
ProcessTrafficCapture::~ProcessTrafficCapture()=default;
void ProcessTrafficCapture::configure(bool enabled){p_->model.call("configure",{{"enabled",enabled}});}
void ProcessTrafficCapture::gate(bool enabled)noexcept{pt_process_gate(p_->gate,enabled);}
Json ProcessTrafficCapture::drain(RankingAccumulator& out){
 const auto result=p_->model.call("drain");for(const auto& r:result.at("rows"))
  out.add(r.at("minute"),r.at("source"),r.at("kind"),{r.at("key"),r.at("name"),r.at("path"),r.at("attribution")},r.at("family"),r.at("upload"),r.at("download"),r.at("quality"));
 return result.at("status");
}
}
