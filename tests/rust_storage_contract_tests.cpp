#include "pulsetrace/campus.hpp"
#include "pulsetrace/pending_store.hpp"
#include "reference/campus.hpp"
#include "reference/pending_store.hpp"
#include <windows.h>
#include <iostream>
#include <fstream>
namespace pt=pulsetrace;
namespace old=pulsetrace_campus_reference;
namespace journal=pulsetrace_pending_reference;
using pt::Json;
namespace {
std::uint64_t checks{},seed=0x946eb330e6c9a121ULL;
std::uint64_t next(){seed^=seed<<13;seed^=seed>>7;seed^=seed<<17;return seed;}
void check(bool ok,const char* message){++checks;if(!ok)throw std::runtime_error(message);}
template<class F>bool rejects(F f){try{f();return false;}catch(...){return true;}}
void mapping(){
 for(const std::string unit:{"B","KB","MB","GB","TB","KiB","MiB","GiB","TiB","bad"})for(int radix:{1000,1024,123}){
  const auto a=rejects([&]{pt::campus_unit_factor(unit,radix);}),b=rejects([&]{old::campus_unit_factor(unit,radix);});check(a==b,"campus unit rejection parity");if(!a)check(pt::campus_unit_factor(unit,radix)==old::campus_unit_factor(unit,radix),"campus unit factor parity");
 }
 for(const std::string url:{"","http://","https://campus.example/使用","HTTPS://CAMPUS.EXAMPLE/usage","http://localhost:8080/a","https://u@campus.example/","https://campus.example/?q=1","https://campus.example/#a","http://bad host/a","ftp://campus.example/a","https://campus.example\\a"}){
  const auto a=rejects([&]{pt::normalize_campus_portal_url(url);}),b=rejects([&]{old::normalize_campus_portal_url(url);});check(a==b,"portal validation parity");if(!a)check(pt::campus_origin(url)==old::campus_origin(url),"portal origin parity");
 }
 const std::vector<Json> values{nullptr,false,true,0,1.5,-1,"","text","bytes","auto","manual","selector","formula","disabled","#usage",1024,"GB","monthly","2024-02-29",Json::object(),Json::array()};
 const std::vector<std::string> keys{"mode","selector","kind","unit","value","confidence","cycle","reset_on_cycle","accounting_confirmed","confirmed_month","traffic_radix","scope","period","start_date","unknown"};
 const std::vector<Json> seeds{
  {{"balance",{{"mode","auto"},{"selector","#balance"},{"kind","currency"},{"unit","CNY"},{"confidence",1}}}},
  {{"used_bytes",{{"mode","manual"},{"kind","bytes"},{"value",1.5},{"unit","GB"}}}},
  {{"used_free_bytes",{{"mode","formula"},{"formula","min(used_bytes, free_quota_bytes)"},{"kind","bytes"}}}},
  {{"billing_cycle",{{"mode","manual"},{"kind","text"},{"value","cycle"},{"unit","text"},{"period","yearly"},{"start_date","2024-02-29"}}}}
 };
 for(unsigned i=0;i<12000;++i){auto a=seeds[next()%seeds.size()];a.begin().value()[keys[next()%keys.size()]]=values[next()%values.size()];auto b=a;
  pt::normalize_campus_mapping(a);old::normalize_campus_mapping(b);check(a==b,"mapping migration parity");
  check(rejects([&]{pt::validate_campus_mapping(a);})==rejects([&]{old::validate_campus_mapping(b);}),"mapping validation parity");
 }
 for(unsigned i=0;i<2000;++i){const auto n=next();const double amount=static_cast<double>(n%1000000)/100.0;
  Json snapshot={{"used_bytes",amount*1e6},{"details",{{"web_units",{{"used_bytes","MB"}}},{"web_values",{{"used_bytes",amount*1e6}}}}}};
  if(i%7==0)snapshot["measurement"]={{"raw_readings",{{"used_bytes",{{"value",amount},{"unit","MB"}}}}},{"status","observed"}};
  check(pt::campus_measurement(snapshot)==old::campus_measurement(snapshot),"legacy measurement parity");
 }
}
void thresholds(){
 Json config={{"campus_enabled",true},{"campus_traffic_radix",1024},{"campus_alerts",{{"free_enabled",true},{"balance_enabled",true},{"free_gb",5.0},{"balance_cny",10.0}}}};
 const auto selector=[](const char* unit){return Json{{"mode","selector"},{"selector","#test"},{"kind","bytes"},{"unit",unit},{"confidence",1}};};
 Json rule={{"updated_ms",1},{"fields",{{"balance",selector("CNY")},{"free_remaining_bytes",selector("GB")},{"free_quota_bytes",{{"mode","manual"},{"kind","bytes"},{"unit","GB"},{"value",100}}},{"used_free_bytes",{{"mode","formula"},{"kind","bytes"},{"formula","min(used_bytes, free_quota_bytes)"},{"accounting_confirmed",true},{"cycle","2020-01-31/monthly"}}},{"used_bytes",selector("GB")},{"billing_cycle",{{"mode","manual"},{"kind","text"},{"unit","text"},{"value","2020-01-31/monthly"},{"period","monthly"},{"start_date","2020-01-31"}}}}}};
 Json receipts=Json::object(),original_receipts=Json::object();
 for(unsigned i=0;i<3000;++i){const auto n=next();const auto now=1700000000000LL+static_cast<std::int64_t>(i)*86400000;
  Json snapshot={{"quality",i%17==0?"low_confidence":"confirmed"},{"observed_ms",now-static_cast<std::int64_t>(n%172800000)},{"balance",static_cast<double>(n%2000)/100},{"cycle_text","legacy"},{"measurement",{{"raw_readings",{{"free_remaining_bytes",{{"value",static_cast<double>(n%1000)/100},{"unit","GB"}}},{"used_bytes",{{"value",98},{"unit","GB"}}}}}}}};
  config["campus_traffic_radix"]=i%2?1024:1000;
  if(i%3==0)snapshot["measurement"]["raw_readings"].erase("free_remaining_bytes");
  auto a=pt::campus_thresholds(config,rule,snapshot,now);auto b=old::campus_thresholds(config,rule,snapshot,now);
  check(a.flags()==b.flags()&&a.cycle==b.cycle,"billing threshold/civil period parity");
  auto due=pt::campus_due_alerts(a,receipts,now),original_due=old::campus_due_alerts(b,original_receipts,now);
  check(due==original_due&&receipts==original_receipts,"alert receipt/cooldown parity");
 }
}
void files(){
 const auto root=std::filesystem::absolute("build/rust-storage-contract-"+std::to_string(GetCurrentProcessId())+"-"+std::to_string(GetTickCount64()));
 std::filesystem::create_directories(root);pt::PendingStore current(root/"pending");journal::PendingStore reference(root/"pending");
 Json batch={{"format",1},{"session","123-456"},{"revision",1},{"rows",Json::array({{{"minute",1},{"module","keyboard"},{"metric","30"},{"value",42}}})},{"events",Json::array()},{"usage",Json::array()},{"rankings",Json::array()},{"music",Json::array()}};
 current.stage(batch);check(current.files()==reference.files()&&reference.read(current.files()[0])==batch,"Rust journal read by original C++");
 batch["revision"]=2;reference.stage(batch);check(current.read(reference.files()[0])==batch,"original journal read by Rust");current.acknowledge("123-456");check(current.files().empty()&&reference.files().empty(),"journal acknowledgement parity");current.acknowledge("123-456");reference.acknowledge("123-456");
 for(const std::string& id:std::vector<std::string>{"","../escape","abc","123_456",std::string(101,'1')}){auto b=batch;b["session"]=id;check(rejects([&]{current.stage(b);})==rejects([&]{reference.stage(b);}),"pending identity validation parity");}
 Json rules={{"format",1},{"portals",Json::array({{{"origin","https://campus.example"},{"fields",{{"balance",{{"mode","manual"},{"unit","CNY"},{"value",42}}}}},{"extension","保留"}}})}};
 pt::save_campus_rules(root,rules);check(old::load_campus_rules(root)==rules,"Rust rules read by original C++");old::save_campus_rules(root,rules);check(pt::load_campus_rules(root)==rules,"original rules read by Rust");
}
}
int main(){try{mapping();thresholds();files();std::cout<<checks<<" campus/journal contract checks passed\n";return 0;}catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
