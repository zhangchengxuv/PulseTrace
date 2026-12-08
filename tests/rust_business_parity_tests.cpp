#include "pulsetrace/update.hpp"
#include "pulsetrace/traffic_rankings.hpp"
#include "reference/update.hpp"
#include "reference/traffic_rankings.hpp"
#include "pulsetrace/protocol.hpp"
#include "reference/protocol.hpp"
#include <iostream>
#include <stdexcept>
namespace pt=pulsetrace;
namespace old=pulsetrace_reference;
using pt::Json;
namespace {
std::uint64_t checks{},seed=0xbff328ab9e135071ULL;
std::uint64_t next(){seed^=seed<<13;seed^=seed>>7;seed^=seed<<17;return seed;}
void check(bool ok,const char* message){++checks;if(!ok)throw std::runtime_error(message);}
template<class F>bool rejects(F f){try{f();return false;}catch(...){return true;}}
template<class T>Json identity(const T& a){return {{"key",a.key},{"name",a.name},{"path",a.path},{"attribution",a.attribution}};}
void versions(){
 for(unsigned i=0;i<20000;++i){const auto n=next();
  const auto a=std::to_string(n%100)+"."+std::to_string(n%17)+"."+std::to_string(n%43)+(i%3==0?"-rc."+std::to_string(n%7):"")+(i%5==0?"+build.09":"");
  const auto b=std::to_string(n%101)+"."+std::to_string(n%19)+"."+std::to_string(n%37)+(i%7==0?"-beta":"");
  const auto x=pt::SemVersion::parse(a),y=pt::SemVersion::parse(b);const auto ox=old::SemVersion::parse(a),oy=old::SemVersion::parse(b);
  check(x.numbers==ox.numbers&&x.pre==ox.pre&&x.compare(y)==ox.compare(oy),"SemVer parity");
 }
 for(const std::string value:{"","1","1.2","1.2.3.4","01.2.3","1.2.3-01","1.2.3-","1.2.3+","1.2.3+x+y","1.2.3-alpha..x","999999999999999999999999999999999.0.1"})
  check(rejects([&]{pt::SemVersion::parse(value);})==rejects([&]{old::SemVersion::parse(value);}),"invalid SemVer parity");
 const std::vector<std::string> urls{"https://github.com/zhangchengxuv/PulseTrace/releases/download/v1/x.exe","https://api.github.com/repos/zhangchengxuv/PulseTrace/releases?x=1","https://gitee.com/zhangchenxuv/pulse-trace/releases/1","https://github.com@evil.test/x","https://github.com:443/zhangchengxuv/PulseTrace/releases/","http://github.com/zhangchengxuv/PulseTrace/releases/","https://release-assets.githubusercontent.com/x","https://gitee-release-file.oss-cn-beijing.aliyuncs.com/a","https://evil.test/x","https://github.com\\evil/x"};
 for(const auto& u:urls)for(bool redirect:{false,true})check(pt::trusted_update_url(u,redirect)==old::trusted_update_url(u,redirect),"update URL parity");
 const auto hash=std::string(64,'A');for(const std::string& text:{hash+"  file.exe",hash+" *file.exe\r\n",hash+" other.exe",hash+" file.exe extra",std::string(63,'0')+" file.exe"}){
  const bool a=rejects([&]{pt::parse_checksum(text,"file.exe");}),b=rejects([&]{old::parse_checksum(text,"file.exe");});check(a==b,"checksum rejection parity");if(!a)check(pt::parse_checksum(text,"file.exe")==old::parse_checksum(text,"file.exe"),"checksum value parity");
 }
}
void protocol(){
 std::vector<Json> seeds;
 for(const std::string type:{"ping","get_status","get_statistics","get_activity","get_music_insights","get_app_usage","get_music","get_rankings","get_ranking_icon","set_monitoring","set_autostart","set_config","campus_pick_field","save_campus_mapping","save_summary_png","selftest_snapshot","cloud_configure","cloud_confirm_restore","cloud_prepare_restore","clear_data","get_monthly_traffic","get_network_calendar","export_csv","get_active_duration","get_usage_icon","set_zen_stream","selftest_zen"})seeds.push_back({{"type",type},{"request_id",1},{"params",Json::object()}});
 seeds.push_back({{"type","get_statistics"},{"request_id",4},{"params",{{"from",0},{"to",20000000},{"bucket",60},{"time_zone","local"}}}});
 seeds.push_back({{"type","get_activity"},{"request_id",7},{"params",{{"from",100},{"to",200},{"view","year"},{"metric","active"},{"time_zone","UTC"}}}});
 seeds.push_back({{"type","get_music_insights"},{"request_id",9},{"params",{{"from",0},{"to",20000000},{"bucket",1},{"time_zone","UTC"},{"player","all"},{"group","songs"},{"merge",false}}}});
 seeds.push_back({{"type","get_rankings"},{"request_id",11},{"params",{{"from",0},{"to",20000000},{"source","mihomo"},{"kind","app"},{"family",4}}}});
 const std::vector<Json> values{nullptr,0,1,1.0,-1,9007199254740992ULL,true,"UTC","local","all","DELETE","RESTORE",Json::array(),Json::object()};
 const std::vector<std::string> keys{"from","to","bucket","time_zone","enabled","method","month","view","metric","player","group","merge","family","kind","source","key","confirmation","token","png","fields","field","action","unexpected"};
 for(unsigned i=0;i<10000;++i){auto r=seeds[next()%seeds.size()];
  if(i%3!=0)r["params"][keys[next()%keys.size()]]=values[next()%values.size()];if(i%11==0)r["request_id"]=values[next()%values.size()];if(i%29==0)r["extra"]=true;
  Json id,original_id;const auto raw=r.dump();Json a,b;
  const auto rejected=rejects([&]{a=pt::parse_message(raw,&id);}),original_rejected=rejects([&]{b=old::parse_message(raw,&original_id);});
  check(rejected==original_rejected&&id==original_id,"request validation/correlation parity");if(!rejected)check(a==b,"validated message parity");
 }
 for(const std::string raw:{"{}","{\"type\":\"ping\",\"request_id\":1,\"params\":{},\"params\":{}}","{\"type\":\"ping\",\"request_id\":2,\"params\":{\"x\":{\"k\":1,\"k\":2}}}","{\"type\":\"ping\",\"request_id\":1.0,\"params\":{}}"}){
  Json id,oid;check(rejects([&]{pt::parse_message(raw,&id);})==rejects([&]{old::parse_message(raw,&oid);})&&id==oid,"ambiguous message ID parity");
 }
 for(unsigned depth=0;depth<25;++depth){const auto raw="{\"type\":\"set_config\",\"request_id\":5,\"params\":{\"theme\":"+std::string(depth,'[')+"0"+std::string(depth,']')+"}}";Json id,oid;
  check(rejects([&]{pt::parse_message(raw,&id);})==rejects([&]{old::parse_message(raw,&oid);})&&id==oid,"JSON depth boundary parity");
 }
 for(const std::wstring& s:std::vector<std::wstring>{L"",L"a",L"D:\\",L"a\\\"b",L"路径\\file.exe",std::wstring(1,static_cast<wchar_t>(0xd800))})check(pt::quote_windows_argument(s)==old::quote_windows_argument(s),"UTF16 Windows quoting parity");
}
void ranking(){
 for(const std::string path:{"C:\\App\\tool.exe","C:/App/../Bin/Tool.EXE","C:\\a\\.\\b\\..","C:\\a\\..\\..\\foo.exe","C:\\a\\","C:\\a\\..","C:\\","\\\\server\\a.exe","relative.exe","C:\\Windows\\System32\\svchost.exe","C:\\工具\\a.exe"})
  check(identity(pt::ranking_identity(path,"reported.exe"))==identity(old::ranking_identity(path,"reported.exe")),"ranking path identity parity");
 for(const std::string host:{"Example.COM.","例子.测试","127.0.0.1","001.2.3.4","::1","a..b","foo..","-bad.example","a/b","xn--fsqu00a.xn--0zwm56d","ß.de","Σ.example","foo_bar.example"})check(pt::ranking_domain(host)==old::ranking_domain(host),"IDNA domain parity");
 pt::RankingAccumulator current;old::RankingAccumulator reference;
 for(unsigned i=0;i<33010;++i){const std::string key="app"+std::to_string(i);const auto up=i%97==0?~std::uint64_t{}:i*100ULL;
  current.add(i%3,"mihomo",i%2?"app":"domain",{key,key,"","reported_name_only"},i%3==0?4:i%3==1?6:0,up,20,i%4);
  reference.add(i%3,"mihomo",i%2?"app":"domain",{key,key,"","reported_name_only"},i%3==0?4:i%3==1?6:0,up,20,i%4);
 }
 check(current.rows()==reference.rows()&&current.capacity_events()==reference.capacity_events(),"ranking capacity/saturation parity");
 current.clear_domains();reference.clear_domains();check(current.rows()==reference.rows(),"clear domains parity");current.discard_before(2);reference.discard_before(2);check(current.rows()==reference.rows(),"ranking prune parity");
 current.clear();reference.clear();check(current.rows()==reference.rows()&&current.capacity_events()==reference.capacity_events(),"ranking clear parity");
 pt::MihomoDeltaTracker tracker;old::MihomoDeltaTracker old_tracker;
 std::int64_t now=1700000000000LL;
 for(unsigned i=0;i<4000;++i){const auto n=next();now+=i%97==0?15000:1000;
  Json connections=Json::array();for(unsigned j=0;j<4;++j){if((n>>j)&1)connections.push_back({{"id",std::to_string(j)},{"start",j%2?"2023-11-14T22:13:20.123456789Z":"2023-11-15T06:13:20.1+08:00"},{"upload",i%113==0?0:i*100+j},{"download",i%151==0?0:i*200+j},{"metadata",{{"processPath",j%2?"C:\\Bin\\a.exe":""},{"process","app.exe"},{"host",j%2?"例子.测试":"127.0.0.1"},{"destinationIP",j%2?"2001:db8::1":"192.0.2.1"},{"network","tcp"}}}});}
  Json doc={{"connections",i%47==0?Json(nullptr):connections},{"uploadTotal",i%109==0?0:i*1000},{"downloadTotal",i%127==0?0:i*2000}};
  const auto a=tracker.consume(doc,now,i%3!=0,current),b=old_tracker.consume(doc,now,i%3!=0,reference);
  check(a==b,"Mihomo delta diagnostics parity");if(i%137==0)check(current.rows()==reference.rows(),"Mihomo aggregation parity");
  if(i%173==0){tracker.interrupt();old_tracker.interrupt();}if(i%613==0){tracker.reset();old_tracker.reset();}
 }
 check(current.rows()==reference.rows(),"final Mihomo rows parity");
}
}
int main(){try{versions();ranking();protocol();std::cout<<checks<<" business model parity checks passed\n";return 0;}catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
