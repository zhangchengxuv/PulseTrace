#include "pulsetrace/traffic_rankings.hpp"
namespace pulsetrace {
void validate_controller(const std::string& url){rust::Model(9).call("validate_controller",{{"url",url}});}
struct TrafficRankings::Impl {
 rust::Model model{21};
 explicit Impl(const std::filesystem::path& data){const auto path=data.u8string();model.call("initialize",{{"path",std::string(path.begin(),path.end())}});}
};
TrafficRankings::TrafficRankings(const std::filesystem::path& data):p_(std::make_unique<Impl>(data)){}
TrafficRankings::~TrafficRankings(){stop();}
void TrafficRankings::stop(){p_->model.call("stop");}
void TrafficRankings::configure(const Json& config,bool monitoring){p_->model.call("configure",{{"config",config},{"monitoring",monitoring}});}
bool TrafficRankings::quiesce(const Json& config){return p_->model.call("quiesce",{{"config",config},{"monitoring",false}}).get<bool>();}
Json TrafficRankings::status()const{return p_->model.call("status");}
Json TrafficRankings::rows()const{return p_->model.call("rows");}
Json TrafficRankings::rates()const{return p_->model.call("rates");}
void TrafficRankings::persisted_before(std::int64_t minute){p_->model.call("persisted_before",{{"minute",minute}});}
void TrafficRankings::clear(bool domains){p_->model.call("clear",{{"domains_only",domains}});}
void TrafficRankings::set_secret(const std::string& secret){p_->model.call("set_secret",{{"secret",secret}});}
}
