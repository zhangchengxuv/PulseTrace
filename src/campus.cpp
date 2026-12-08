#include "pulsetrace/campus.hpp"
#include "pulsetrace/rust_json.hpp"
namespace pulsetrace {
namespace {
Json campus_call(const char* operation,Json params){return rust::Model(8).call(operation,std::move(params));}
std::string path_utf8(const std::filesystem::path& path){const auto s=path.u8string();return {s.begin(),s.end()};}
}
double campus_unit_factor(const std::string& unit,int radix){return campus_call("unit_factor",{{"unit",unit},{"radix",radix}}).get<double>();}
Json campus_measurement(const Json& snapshot){return campus_call("measurement",snapshot);}
std::string normalize_campus_portal_url(const std::string& value){return campus_call("portal",{{"value",value}}).get<std::string>();}
std::string campus_origin(const std::string& value){return campus_call("origin",{{"value",value}}).get<std::string>();}
Json load_campus_rules(const std::filesystem::path& data){return campus_call("load_rules",{{"directory",path_utf8(data)}});}
void save_campus_rules(const std::filesystem::path& data,const Json& rules){campus_call("save_rules",{{"directory",path_utf8(data)},{"rules",rules}});}
Json campus_rule_for(const Json& rules,const std::string& origin){return campus_call("rule_for",{{"rules",rules},{"origin",origin}});}
void validate_campus_mapping(const Json& mapping){campus_call("validate_mapping",mapping);}
void normalize_campus_mapping(Json& mapping){mapping=campus_call("normalize_mapping",mapping);}
Json CampusThresholds::flags()const{return {{"low_free",low_free},{"low_balance",low_balance}};}
void validate_campus_alert_settings(const Json& settings){campus_call("validate_alerts",settings);}
CampusThresholds campus_thresholds(const Json& config,const Json& rule,const Json& snapshot,std::int64_t now){
 const auto r=campus_call("thresholds",{{"config",config},{"rule",rule},{"snapshot",snapshot},{"now_ms",now}});return {r.at("low_free"),r.at("low_balance"),r.at("cycle")};
}
Json campus_due_alerts(const CampusThresholds& thresholds,Json& receipts,std::int64_t now){
 auto value=thresholds.flags();value["cycle"]=thresholds.cycle;
 const auto r=campus_call("due_alerts",{{"thresholds",value},{"receipts",receipts},{"now_ms",now}});receipts=r.at("receipts");return r.at("due");
}
}
