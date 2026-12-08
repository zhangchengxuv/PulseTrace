#include "pulsetrace/network_monitor.hpp"
namespace pulsetrace {
NetworkMonitor::NetworkMonitor(CaptureWindow* window):capture_(std::make_unique<NdisCapture>(window)){}
NetworkMonitor::~NetworkMonitor()=default;
NetworkMonitor::NetworkMonitor(NetworkMonitor&&)noexcept=default;
NetworkMonitor& NetworkMonitor::operator=(NetworkMonitor&&)noexcept=default;
void NetworkMonitor::reset_baseline(){model_.call("reset");capture_->configure(false,0,0,{});}
NetworkSample NetworkMonitor::sample(std::int64_t minute,bool enabled,const std::string& selected){
 auto sample=model_.call("sample",{{"minute",minute},{"enabled",enabled},{"selected",selected}});
 const auto& capture=sample.at("capture");capture_->configure(capture.at("enabled"),capture.at("index"),capture.at("luid"),capture.at("mac").get<std::array<std::uint8_t,6>>());
 const auto protocol=capture_->snapshot(minute,sample["rows"]);
 sample=model_.call("finish",{{"sample",std::move(sample)},{"protocol_capture",protocol}});
 return {std::move(sample["status"]),std::move(sample["rows"]),std::move(sample["events"])};
}
}
