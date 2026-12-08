#include "pulsetrace/monthly_traffic.hpp"
namespace pulsetrace {
MonthlyTrafficStore::MonthlyTrafficStore(std::filesystem::path directory){
 const auto path=std::filesystem::absolute(directory).u8string();model_.call("open",{{"directory",std::string(path.begin(),path.end())}});
}
std::string MonthlyTrafficStore::month_at(std::int64_t minute)const{return model_.call("month",{{"minute",minute}}).get<std::string>();}
void MonthlyTrafficStore::save(const std::string& session,const Json& rows){model_.call("save",{{"session",session},{"rows",rows}});}
void MonthlyTrafficStore::recover(const DatabaseManager& source){
 model_.call("recover_begin");try{source.visit_traffic([&](const auto& session,const auto& rows){model_.call("recover_feed",{{"session",session},{"rows",rows}});});model_.call("recover_end");}
 catch(...){try{model_.call("recover_abort");}catch(...){}throw;}
}
Json MonthlyTrafficStore::query(const std::string& month)const{return model_.call("query",{{"month",month}});}
Json MonthlyTrafficStore::daily(const std::string& month)const{return model_.call("daily",{{"month",month}});}
void MonthlyTrafficStore::clear(){model_.call("clear");}
}
