#include "pulsetrace/rust_json.hpp"
#include "reference/campus.hpp"
#include <iostream>
#include <tuple>
#include <cmath>
using pulsetrace::Json;
namespace reference {
using pulsetrace_campus_reference::normalize_campus_portal_url;
using pulsetrace_campus_reference::campus_origin;
using pulsetrace_campus_reference::validate_campus_alert_settings;
#include "reference/controller_endpoint.inc"
void validate_controller(const std::string& url){if(!url.empty())endpoint(url);}
#include "reference/config_validation.inc"
Json defaults(){Json config_;
#include "reference/config_defaults.inc"
return config_;}
}
namespace {
template<class F>bool rejects(F f){try{f();return false;}catch(...){return true;}}
std::uint64_t checks{};
void check(bool value,const char* what){++checks;if(!value)throw std::runtime_error(what);}
}
int main(){try{
 pulsetrace::rust::Model settings(9);const auto defaults=reference::defaults();check(defaults==settings.call("defaults"),"default configuration parity");
 const std::vector<Json> candidates{nullptr,false,true,-201,-1,0,1,5,8,12,15,30,32,60,120,200,300,365,3600,43200,65535,0.5,1.0,"","system","light","UTC","school","GB","GiB","legacy_bytes","#3498db","C:\\synthetic.exe","http://127.0.0.1:9090",Json::array(),Json::object(),Json::array({"synthetic"}),Json::array({false}),{{"free_enabled",true},{"balance_enabled",false},{"free_gb",5.0},{"balance_cny",10.0}}};
 for(auto it=defaults.begin();it!=defaults.end();++it){
  for(const auto& value:candidates){auto cfg=defaults;cfg[it.key()]=value;const bool current=rejects([&]{settings.call("validate",cfg);}),previous=rejects([&]{reference::validate_config(cfg);});if(current!=previous)throw std::runtime_error("configuration parity: "+it.key()+"="+value.dump());++checks;}
  auto cfg=defaults;cfg.erase(it.key());check(rejects([&]{settings.call("validate",cfg);})==rejects([&]{reference::validate_config(cfg);}),"missing config key parity");
 }
 for(const std::string& host:std::vector<std::string>{"127.0.0.1","[::1]","localhost","example.test","127.1","LOCALHOST","user@localhost"})for(const std::string& port:std::vector<std::string>{"","0","1","9090","65535","65536","00080","999999","+80","80/path","80?x"})for(const char* scheme:{"http://","https://","HTTP://","ftp://"}){
  const auto url=std::string(scheme)+host+":"+port;
  check(rejects([&]{settings.call("validate_controller",{{"url",url}});})==rejects([&]{reference::validate_controller(url);}),"controller origin validation parity");
 }
 std::cout<<checks<<" Rust/C++ configuration contract checks passed\n";return 0;
 }catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
