#include "pulsetrace/traffic_rankings.hpp"
namespace pulsetrace {
namespace {
Json identity_json(const RankingIdentity& id){return {{"key",id.key},{"name",id.name},{"path",id.path},{"attribution",id.attribution}};}
}
RankingIdentity ranking_identity(const std::string& path,const std::string& name){
 const auto r=rust::Model(4).call("identity",{{"path",path},{"name",name}});return {r.at("key"),r.at("name"),r.at("path"),r.at("attribution")};
}
std::string ranking_domain(const std::string& host){return rust::Model(4).call("domain",{{"host",host}}).get<std::string>();}
bool process_lifetime_contains(std::uint64_t birth,std::uint64_t exit,std::uint64_t first,std::uint64_t last)noexcept{return rust::pt_process_lifetime_contains(birth,exit,first,last);}
void RankingAccumulator::add(std::int64_t minute,const std::string& source,const std::string& kind,const RankingIdentity& id,int family,std::uint64_t up,std::uint64_t down,unsigned quality){
 model_.call("add",{{"minute",minute},{"source",source},{"kind",kind},{"identity",identity_json(id)},{"family",family},{"upload",up},{"download",down},{"quality",quality}});
}
Json RankingAccumulator::rows()const{return model_.call("rows");}
void RankingAccumulator::discard_before(std::int64_t minute){model_.call("discard_before",{{"minute",minute}});}
void RankingAccumulator::clear_domains(){model_.call("clear_domains");}
void RankingAccumulator::clear(){model_.call("clear");}
void MihomoDeltaTracker::reset(){model_.call("reset");}
void MihomoDeltaTracker::interrupt(){model_.call("interrupt");}
Json MihomoDeltaTracker::consume(const Json& document,std::int64_t time,bool domains,RankingAccumulator& out){
 const auto result=model_.call("consume",{{"document",document},{"time_ms",time},{"domains",domains}});
 for(const auto& r:result.at("rows"))out.add(r.at("minute"),r.at("source"),r.at("kind"),
  {r.at("key"),r.at("name"),r.at("path"),r.at("attribution")},r.at("family"),r.at("upload"),r.at("download"),r.at("quality"));
 return result.at("status");
}
}
