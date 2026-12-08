#include "pulsetrace/database.hpp"
#include "pulsetrace/cloud_backup.hpp"
#include "pulsetrace/protocol.hpp"
#include "pulsetrace/raw_input_host.hpp"
#include "reference/database.hpp"
#include <fstream>
#include <iostream>
#include <random>
namespace pulsetrace_cloud_reference {
pulsetrace::CloudBytes cloud_encrypt(std::span<const unsigned char>,const std::string&);
pulsetrace::CloudBytes cloud_decrypt(std::span<const unsigned char>,const std::string&);
std::string cloud_sha256(std::span<const unsigned char>);
}
using pulsetrace::Json;
namespace {
std::uint64_t checks{};
void same(const Json& a,const Json& b,const char* what){++checks;if(a!=b)throw std::runtime_error(std::string(what)+"\nRust: "+a.dump()+"\nC++: "+b.dump());}
template<class DB>Json activity(DB& db,std::int64_t from,std::int64_t to,int width,bool local,const std::string& exclude,std::int64_t floor){
 Json out=Json::array();for(const auto& [minute,c]:db.activity_counts(from,to,width,local,exclude,floor)){
  Json row={{"minute",minute}};const std::optional<std::int64_t>* fields[]{&c.keyboard,&c.mouse,&c.wheel,&c.coverage,&c.network};int i=0;for(const char* key:{"keyboard","mouse","wheel","coverage","network"}){row[key]=*fields[i]?Json(**fields[i]):Json(nullptr);++i;}out.push_back(row);
 }return out;
}
template<class DB>Json traffic(DB& db){Json out=Json::array();db.visit_traffic([&](const auto& session,const auto& rows){out.push_back({{"session",session},{"rows",rows}});});return out;}
std::string read(const std::filesystem::path& p){std::ifstream f(p,std::ios::binary);return {std::istreambuf_iterator<char>(f),{}};}
}
int main(){try{
 const auto root=std::filesystem::absolute("data/tests/rust-database-parity-"+std::to_string(pulsetrace::utc_now_ms()));std::filesystem::create_directories(root);
 pulsetrace::DatabaseManager db(root/"rust.sqlite3");pulsetrace_database_reference::DatabaseManager old(root/"cpp.sqlite3");
 std::mt19937_64 rng(0x50756c7365547261ULL);constexpr std::int64_t first=29800000;
 for(int s=0;s<6;++s){const auto session="synthetic-"+std::to_string(s);Json rows=Json::array(),usage=Json::array(),music=Json::array(),rankings=Json::array(),events=Json::array();
  for(int i=0;i<600;++i){const auto minute=first+i*7;const auto n=rng()%100000;
   for(const auto& [module,metric]:std::vector<std::pair<std::string,std::string>>{{"keyboard","30"},{"keyboard_repeat","30"},{"mouse","all/left"},{"mouse","all/wheel_up"},{"input","coverage_ms"},{"network","interface_upload_bytes"},{"network","interface_download_bytes"}})rows.push_back({{"minute",minute},{"module",module},{"metric",metric},{"value",n}});
   Json ip={{"minute",minute},{"interface_id",std::to_string(i%2)},{"source",i%9==0?"other":"synthetic"},{"basis","ip_lengths"},{"quality",i%7==0?"incomplete_observation":"observed_unverified_reference"},{"ipv4_up",n},{"ipv4_down",n/2},{"ipv6_up",n*2},{"ipv6_down",n/3},{"accepted",5},{"rejected",i%3},{"unsupported",i%2},{"events_lost",i%4},{"buffers_lost",i%5}};
   rows.push_back({{"minute",minute},{"module","network_ip"},{"metric",std::to_string(i%2)+"/quality_state"},{"value",0},{"ip_record",ip}});
   usage.push_back({{"minute",minute},{"key","app-"+std::to_string(i%5)},{"name","Synthetic 编辑器"},{"path","C:\\synthetic\\editor.exe"},{"foreground_ms",50000},{"active_ms",static_cast<int>(n%50000)}});
   music.push_back({{"minute",minute},{"player",i%2?"qq":"netease"},{"key","song-"+std::to_string(i%3)},{"title","Synthetic 曲目"},{"artist","Synthetic artist"},{"album","Synthetic album"},{"duration_ms",180000},{"played_ms",static_cast<int>(n%60001)},{"plays",i%11==0?1:0}});
   rankings.push_back({{"minute",minute},{"source",i%2?"physical":"mihomo"},{"kind",i%3?"app":"domain"},{"key","identity-"+std::to_string(i%13)},{"family",i%2?4:6},{"name","Synthetic 名称"},{"path","C:\\synthetic.exe"},{"attribution","synthetic"},{"upload",n},{"download",n*3},{"quality",i%64}});
   if(i%15==0)events.push_back({{"sequence",i},{"observed_ms",minute*60000},{"kind","synthetic"},{"interface_id","1"},{"name","Synthetic adapter"}});
  }
  Json batch={{"session",session},{"revision",1},{"rows",rows},{"events",events},{"usage",usage},{"music",music},{"rankings",rankings}};
  same(db.save_batch(batch),old.save_batch(batch),"initial batch receipt");same(db.save_batch(batch),old.save_batch(batch),"duplicate batch receipt");batch["revision"]=2;same(db.save_batch(batch),old.save_batch(batch),"absolute update");
 }
 same(db.history_bounds(),old.history_bounds(),"history bounds");
 for(int i=0;i<90;++i){auto from=first+static_cast<std::int64_t>(rng()%2000),to=from+1+static_cast<std::int64_t>(rng()%3000);int width=std::array{1,60,1440}[i%3];bool local=i%2;const auto exclude=i%4?"":"synthetic-2";auto floor=from+100;
  same(db.query(from,to,width,exclude,floor,local),old.query(from,to,width,exclude,floor,local),"count aggregation");
  same(db.protocol_samples(from,to,width,exclude,floor,local),old.protocol_samples(from,to,width,exclude,floor,local),"protocol aggregation");
  same(db.traffic_summary(from,to),old.traffic_summary(from,to),"traffic quality and bases");
  same(db.usage(from,to,exclude,floor,width,local),old.usage(from,to,exclude,floor,width,local),"usage aggregation");
  same(db.active_duration(from,to,exclude,floor),old.active_duration(from,to,exclude,floor),"active duration");
  same(db.music(from,to,exclude,floor),old.music(from,to,exclude,floor),"music aggregation");
  same(activity(db,from,to,width,local,exclude,floor),activity(old,from,to,width,local,exclude,floor),"activity metrics");
  for(bool music:{false,true})same(Json(db.activity_duration(from,to,music,local,exclude,floor)),Json(old.activity_duration(from,to,music,local,exclude,floor)),"day duration");
  same(db.network_events(from,to),old.network_events(from,to),"events order");
  for(const char* source:{"physical","mihomo"})for(const char* kind:{"app","domain"})same(db.rankings(from,to,source,kind,exclude,floor),old.rankings(from,to,source,kind,exclude,floor),"rankings quality bits");
 }
 same(traffic(db),traffic(old),"bounded traffic stream");
 for(const char* group:{"songs","artists"})for(bool merge:{false,true})for(const char* player:{"all","qq","netease"}){
  Json options={{"from",first},{"to",first+5000},{"group",group},{"merge",merge},{"player",player},{"bucket",60},{"time_zone","UTC"}};
  same(db.music_insights(options,{}),old.music_insights(options,{}),"music efficiency and soundtracks");
 }
 db.export_csv(root/"rust.csv",first,first+1000);old.export_csv(root/"cpp.csv",first,first+1000);same(read(root/"rust.csv"),read(root/"cpp.csv"),"CSV bytes");
 db.prune(first+2000);old.prune(first+2000);db.prune_usage(first+2500);old.prune_usage(first+2500);db.prune_rankings(first+3000);old.prune_rankings(first+3000);
 same(db.query(first,first+5000,60),old.query(first,first+5000,60),"pruned counts");same(db.music(first,first+5000),old.music(first,first+5000),"pruned music");same(traffic(db),traffic(old),"pruned traffic stream");
 db.clear({"synthetic-0"});old.clear({"synthetic-0"});same(db.history_bounds(),old.history_bounds(),"clear preserves receipts");
 Json replay={{"session","synthetic-0"},{"revision",100},{"rows",Json::array()},{"events",Json::array()},{"usage",Json::array()},{"music",Json::array()},{"rankings",Json::array()}};
 same(db.save_batch(replay),old.save_batch(replay),"clear tombstone rejects replay");
 const std::string password="synthetic compatibility 密码";
 for(const std::size_t len:{0u,1u,15u,16u,17u,1024u,65537u}){
  pulsetrace::CloudBytes bytes(len);for(auto& b:bytes)b=static_cast<unsigned char>(rng());
  same(pulsetrace::cloud_sha256(bytes),pulsetrace_cloud_reference::cloud_sha256(bytes),"SHA256 bytes");
  const auto a=pulsetrace::cloud_encrypt(bytes,password),b=pulsetrace_cloud_reference::cloud_encrypt(bytes,password);
  same(pulsetrace::cloud_decrypt(b,password),bytes,"Rust decrypts C++ PTDAV001");same(pulsetrace_cloud_reference::cloud_decrypt(a,password),bytes,"C++ decrypts Rust PTDAV001");
 }
 std::cout<<checks<<" Rust/C++ database and crypto parity checks passed\n";return 0;
 }catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
