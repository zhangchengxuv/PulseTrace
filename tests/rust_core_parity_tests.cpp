#include "reference/core_oracle.hpp"
#include "pulsetrace/rust_json.hpp"
#include <iostream>
using namespace pulsetrace;
using Reply=void(*)(bool,unsigned,const std::uint8_t*,std::size_t,void*);
extern "C" void pt_core_execute(void*,void*,const std::uint8_t*,std::size_t,
 void(*)(const std::uint8_t*,std::size_t,const std::uint8_t*,std::size_t,void*,Reply,void*),void*,void(*)(bool,const std::uint8_t*,std::size_t,void*));
namespace {
std::uint64_t checks{};
void same(const Json& a,const Json& b,const std::string& message){++checks;if(a!=b)throw std::runtime_error(message+"\nRust: "+a.dump()+"\nC++: "+b.dump());}
Json run(pulsetrace_core_reference::CoreOracle& old,rust::Model& db,const Json& request){
 Json env={{"config",old.config_},{"state",old.state_},{"rules",old.campus_rules_},{"input",old.input_rows_},{"unsaved_rankings",old.unsaved_rankings_},
 {"directory",old.data_.generic_string()},{"session",old.session_},{"now_ms",utc_now_ms()},{"tick",GetTickCount64()},{"pid",GetCurrentProcessId()},{"generation",0},{"enabled",false},{"quiescing",false},{"stopping",false},{"database_available",true},{"network_rows",old.network_rows_},{"network_events",old.network_events_}};
 struct Context{pulsetrace_core_reference::CoreOracle& old;Json value;std::string error;};Context context{old,{},{}};const auto input=Json{{"env",env},{"request",request}}.dump();
 pt_core_execute(db.native_handle(),nullptr,reinterpret_cast<const std::uint8_t*>(input.data()),input.size(),
 [](const std::uint8_t* bytes,std::size_t len,const std::uint8_t*,std::size_t,void* opaque,Reply reply,void* output)noexcept{
  try{auto& old=static_cast<Context*>(opaque)->old;auto request=Json::parse(bytes,bytes+len);const auto operation=request.at("operation");const auto p=request.at("params");Json value;
   if(operation=="rows"){auto kind=p.at("kind");value=kind=="music"?old.music_->rows():kind=="usage"?old.usage_->rows():old.rankings_->rows();}
   else if(operation=="status"){auto kind=p.at("kind");value=kind=="core"?old.status():kind=="music"?old.music_->status():kind=="usage"?old.usage_->status():old.rankings_->status();}
   else if(operation=="rates")value=old.rankings_->rates();else throw std::runtime_error("unexpected host effect in query corpus");
   const auto result=value.dump();reply(true,0,reinterpret_cast<const std::uint8_t*>(result.data()),result.size(),output);
  }catch(const std::exception& e){const std::string error=e.what();reply(false,0,reinterpret_cast<const std::uint8_t*>(error.data()),error.size(),output);}},&context,
 [](bool ok,const std::uint8_t* bytes,std::size_t len,void* opaque)noexcept{auto& context=*static_cast<Context*>(opaque);try{if(ok)context.value=Json::parse(bytes,bytes+len);else context.error.assign(reinterpret_cast<const char*>(bytes),len);}catch(...){context.error="invalid Rust response";}});
 if(!context.error.empty())throw std::runtime_error(context.error);return context.value;
}
}
int main(){try{
 const auto root=std::filesystem::absolute("data/tests/rust-core-"+std::to_string(utc_now_ms()));std::filesystem::create_directories(root);
 const auto file=root/"monitor.db";DatabaseManager database(file);rust::Model db(10);db.call("open",{{"file",file.generic_string()}});
 pulsetrace_core_reference::CoreOracle old;old.data_=root;old.config_=rust::Model(9).call("defaults");old.config_["music_enabled"]=true;old.session_="123-456";
 old.state_={{"session",old.session_},{"input_error",""},{"keyboard_presses_session",12},{"mouse_clicks_session",7}};old.campus_rules_={{"format",1},{"portals",Json::array()}};
 const auto now=utc_now_ms()/60000,first=now-1000;
 const auto append=[&](std::int64_t minute,int index,Json& counts,Json& usage,Json& music,Json& rankings){
  for(const auto& [module,metric]:std::vector<std::pair<std::string,std::string>>{{"keyboard","30"},{"mouse","left"},{"mouse","wheel_up_events"},{"coverage","observed_ms"},{"network","interface_upload_bytes"},{"network","interface_download_bytes"}})counts.push_back({{"minute",minute},{"module",module},{"metric",metric},{"value",index+1}});
  Json ip={{"minute",minute},{"interface_id","7"},{"source",index%2?"synthetic-a":"synthetic-b"},{"basis","packet_lengths"},{"quality",index%3?"observed_unverified_reference":"incomplete_observation"},{"ipv4_up",index},{"ipv4_down",index*2},{"ipv6_up",index*3},{"ipv6_down",index*4},{"accepted",index},{"rejected",1},{"unsupported",0},{"events_lost",index%5},{"buffers_lost",index%7}};
  counts.push_back({{"minute",minute},{"module","network_ip"},{"metric","7/quality_state"},{"value",1},{"ip_record",ip}});
  usage.push_back({{"minute",minute},{"key","app-"+std::to_string(index%3)},{"name","Synthetic 编辑器"},{"path","C:\\synthetic.exe"},{"foreground_ms",60000},{"active_ms",10000+index}});
  music.push_back({{"minute",minute},{"player",index%2?"qq":"netease"},{"key","track-"+std::to_string(index%4)},{"title","Synthetic 曲目"},{"artist","Synthetic artist"},{"album","Synthetic album"},{"duration_ms",180000},{"played_ms",30000},{"plays",index%3==0?1:0}});
  rankings.push_back({{"minute",minute},{"source",index%2?"mihomo":"windows_etw"},{"kind",index%3?"app":"domain"},{"key","rank-"+std::to_string(index%5)},{"family",index%3==0?0:index%3==1?4:6},{"name","Synthetic"},{"path","C:\\synthetic.exe"},{"attribution","synthetic"},{"upload",index*7},{"download",index*11},{"quality",index%64}});
 };
 for(const auto& session:std::vector<std::string>{"other",old.session_}){
  Json counts=Json::array(),usage=Json::array(),music=Json::array(),rankings=Json::array();for(int i=0;i<180;++i)append(first+i*7,i,counts,usage,music,rankings);
  database.save(session,counts);database.save_usage(session,usage);database.save_music(session,music);database.save_rankings(session,rankings);
 }
 for(int i=0;i<10;++i)append(now-10+i,200+i,old.input_rows_,old.usage_->data,old.music_->data,old.rankings_->data);
 // Network rows are handed over independently from input, as in the live worker.
 Json input=Json::array();for(const auto& r:old.input_rows_){if(r["module"]=="network"||r.contains("ip_record"))old.network_rows_.push_back(r);else input.push_back(r);}old.input_rows_=input;
 old.network_events_=Json::array({{{"observed_ms",now*60000},{"kind","synthetic"},{"interface_id","7"},{"name","Synthetic"}}});
 for(const auto& r:old.rankings_->data){auto rate=r;rate["up_bps"]=12.5;rate["down_bps"]=25.0;old.rankings_->rate.push_back(rate);}
 const auto compare=[&](const char* kind,Json p=Json::object()) {Json request={{"type",kind},{"params",p}};same(run(old,db,request),old.execute(request,&database),kind);};
 for(bool local:{false,true})for(int width:{1,60,1440})for(int span:{60,600,1400}){
  Json p={{"from",now-span},{"to",now+1},{"bucket",width},{"time_zone",local?"local":"UTC"}};
  compare("get_statistics",p);compare("get_app_usage",p);compare("get_music",p);compare("get_active_duration",p);
  for(const char* view:{"summary","rhythm","year"})for(const char* metric:{"keyboard","mouse","network","active","music"}){auto q=p;q["view"]=view;q["metric"]=metric;compare("get_activity",q);}
  for(const char* source:{"mihomo","windows_etw"})for(const char* kind:{"app","domain"})for(int family:{0,4,6}){auto q=p;q["source"]=source;q["kind"]=kind;q["family"]=family;compare("get_rankings",q);}
 }
 for(bool merge:{false,true})for(const char* group:{"songs","artists"})for(const char* player:{"all","qq","netease"})for(int width:{1,60}){Json p={{"from",now-60},{"to",now+1},{"bucket",width},{"time_zone","local"},{"merge",merge},{"group",group},{"player",player}};compare("get_music_insights",p);}
 compare("get_history_bounds");compare("get_campus_status");compare("get_zen_day");compare("ping");compare("get_status");
 std::cout<<checks<<" Rust/C++ core query parity checks passed\n";return 0;
 }catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
