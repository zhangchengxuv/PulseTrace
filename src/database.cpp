#include "pulsetrace/database.hpp"
#include <sqlite3.h>
#include <stdexcept>
namespace pulsetrace {
namespace {
Json error_detail(sqlite3 *db,const char *phase,const char *sql,const std::string &path){
 const int extended=db?sqlite3_extended_errcode(db):SQLITE_CANTOPEN;
 const char *filename=db?sqlite3_db_filename(db,"main"):nullptr;
 return {{"path",!path.empty()?path:filename?filename:""},{"code",extended&255},{"extended_code",extended},
         {"phase",phase},{"sql",sql?sql:""},{"message",db?sqlite3_errmsg(db):"SQLite connection unavailable"}};
}
}
SQLiteError::SQLiteError(Json detail):std::runtime_error("SQLite "+detail.dump()),details_(std::move(detail)){}
SQLiteError::SQLiteError(sqlite3 *db,const char *phase,const char *sql,const std::string &path):SQLiteError(error_detail(db,phase,sql,path)){}
bool SQLiteError::transient()const noexcept {const int code=details_["code"].get<int>();return code==SQLITE_BUSY||code==SQLITE_LOCKED||code==SQLITE_IOERR||code==SQLITE_CANTOPEN||code==SQLITE_PROTOCOL;}

namespace {
std::string path_utf8(const std::filesystem::path& path){const auto value=path.u8string();return {value.begin(),value.end()};}
template<class F>auto sqlite_call(F&& work)->decltype(work()){
 try{return work();}catch(const rust::BackendError& error){
  const std::string text=error.what();if(text.starts_with("SQLite ")){
   const auto detail=Json::parse(text.substr(7),nullptr,false);
   if(detail.is_object()&&detail.contains("code")&&detail.contains("extended_code")&&detail.contains("phase"))throw SQLiteError::from_details(detail);
  }throw;
 }
}
Json db_call(const rust::Model& model,const char* operation,Json params=Json::object()){
 return sqlite_call([&]{return model.call(operation,std::move(params));});
}
Json range_params(std::int64_t from,std::int64_t to,int bucket,const std::string& exclude,std::int64_t floor,bool local){
 return {{"from",from},{"to",to},{"bucket",bucket},{"exclude",exclude},{"floor",floor},{"local",local}};
}
}
DatabaseManager::DatabaseManager(const std::filesystem::path& file){db_call(model_,"open",{{"file",path_utf8(std::filesystem::absolute(file).lexically_normal())}});}
DatabaseManager::~DatabaseManager()=default;
void DatabaseManager::save(const std::string& session,const Json& rows,const Json& events){db_call(model_,"save",{{"session",session},{"rows",rows},{"events",events}});}
bool DatabaseManager::save_batch(const Json& batch){return db_call(model_,"save_batch",batch).get<bool>();}
Json DatabaseManager::history_bounds()const{return db_call(model_,"history_bounds");}
Json DatabaseManager::query(std::int64_t from,std::int64_t to,int bucket,const std::string& exclude,std::int64_t floor,bool local)const{return db_call(model_,"query",range_params(from,to,bucket,exclude,floor,local));}
void ActivityCounts::add(const std::string& module,const std::string& metric,std::int64_t value){
 const auto index=rust::pt_activity_index(reinterpret_cast<const std::uint8_t*>(module.data()),module.size(),reinterpret_cast<const std::uint8_t*>(metric.data()),metric.size());
 std::optional<std::int64_t>* fields[]{&keyboard,&mouse,&wheel,&coverage,&network};if(index>=0)*fields[index]=fields[index]->value_or(0)+value;
}
std::map<std::int64_t,ActivityCounts> DatabaseManager::activity_counts(std::int64_t from,std::int64_t to,int bucket,bool local,const std::string& exclude,std::int64_t floor)const{
 std::map<std::int64_t,ActivityCounts> result;
 for(const auto& row:db_call(model_,"activity_counts",range_params(from,to,bucket,exclude,floor,local))){
  ActivityCounts counts;std::optional<std::int64_t>* fields[]{&counts.keyboard,&counts.mouse,&counts.wheel,&counts.coverage,&counts.network};int i=0;
  for(const char* key:{"keyboard","mouse","wheel","coverage","network"}){if(!row.at(key).is_null())*fields[i]=row.at(key).get<std::int64_t>();++i;}
  result.emplace(row.at("minute").get<std::int64_t>(),std::move(counts));
 }return result;
}
std::map<std::int64_t,std::int64_t> DatabaseManager::activity_duration(std::int64_t from,std::int64_t to,bool music,bool local,const std::string& exclude,std::int64_t floor)const{
 auto params=range_params(from,to,1440,exclude,floor,local);params["music"]=music;
 std::map<std::int64_t,std::int64_t> result;for(const auto& row:db_call(model_,"activity_duration",params))result.emplace(row.at("minute"),row.at("value"));return result;
}
void DatabaseManager::prune(std::int64_t cutoff){db_call(model_,"prune",{{"cutoff",cutoff}});}
void DatabaseManager::clear(const std::vector<std::string>& sessions){db_call(model_,"clear",{{"sessions",sessions}});}
Json DatabaseManager::network_events(std::int64_t from,std::int64_t to)const{return db_call(model_,"network_events",{{"from",from},{"to",to}});}
Json DatabaseManager::protocol_samples(std::int64_t from,std::int64_t to,int bucket,const std::string& exclude,std::int64_t floor,bool local)const{return db_call(model_,"protocol_samples",range_params(from,to,bucket,exclude,floor,local));}
void DatabaseManager::export_csv(const std::filesystem::path& file,std::int64_t from,std::int64_t to)const{db_call(model_,"export_csv",{{"file",path_utf8(file)},{"from",from},{"to",to}});}
Json DatabaseManager::traffic_summary(std::int64_t from,std::int64_t to)const{return db_call(model_,"traffic_summary",{{"from",from},{"to",to}});}
void DatabaseManager::visit_traffic(const std::function<void(const std::string&,const Json&)>& visitor)const{sqlite_call([&]{model_.visit(visitor);});}
void DatabaseManager::save_rankings(const std::string& session,const Json& rows){db_call(model_,"save_rankings",{{"session",session},{"rows",rows}});}
Json DatabaseManager::rankings(std::int64_t from,std::int64_t to,const std::string& source,const std::string& kind,const std::string& exclude,std::int64_t floor)const{
 auto params=range_params(from,to,1,exclude,floor,false);params["source"]=source;params["kind"]=kind;return db_call(model_,"rankings",params);
}
void DatabaseManager::clear_rankings(bool domains){db_call(model_,"clear_rankings",{{"domains_only",domains}});}
void DatabaseManager::prune_rankings(std::int64_t cutoff){db_call(model_,"prune_rankings",{{"cutoff",cutoff}});}
std::string DatabaseManager::ranking_icon_path(const std::string& source,const std::string& identity)const{return db_call(model_,"ranking_icon_path",{{"source",source},{"identity",identity}}).get<std::string>();}
void DatabaseManager::save_usage(const std::string& session,const Json& rows){db_call(model_,"save_usage",{{"session",session},{"rows",rows}});}
Json DatabaseManager::usage(std::int64_t from,std::int64_t to,const std::string& exclude,std::int64_t floor,int bucket,bool local)const{return db_call(model_,"usage",range_params(from,to,bucket,exclude,floor,local));}
Json DatabaseManager::active_duration(std::int64_t from,std::int64_t to,const std::string& exclude,std::int64_t floor)const{return db_call(model_,"active_duration",range_params(from,to,1,exclude,floor,false));}
void DatabaseManager::prune_usage(std::int64_t cutoff){db_call(model_,"prune_usage",{{"cutoff",cutoff}});}
std::string DatabaseManager::usage_icon_path(const std::string& identity)const{return db_call(model_,"usage_icon_path",{{"identity",identity}}).get<std::string>();}
void DatabaseManager::save_campus_snapshot(const Json& snapshot){db_call(model_,"save_campus_snapshot",snapshot);}
Json DatabaseManager::campus_latest(const std::string& origin)const{return db_call(model_,"campus_latest",{{"origin",origin}});}
void DatabaseManager::save_music(const std::string& session,const Json& rows){db_call(model_,"save_music",{{"session",session},{"rows",rows}});}
Json DatabaseManager::music(std::int64_t from,std::int64_t to,const std::string& exclude,std::int64_t floor)const{return db_call(model_,"music",range_params(from,to,1,exclude,floor,false));}
Json DatabaseManager::music_insights(const Json& options,const MusicInsightLive& live)const{return db_call(model_,"music_insights",{{"options",options},{"live",{{"session",live.session},{"input_floor",live.input_floor},{"music_floor",live.music_floor},{"usage_floor",live.usage_floor},{"input",live.input},{"music",live.music},{"usage",live.usage}}}});}
void DatabaseManager::backup(const std::filesystem::path& destination)const{db_call(model_,"backup",{{"destination",path_utf8(destination)}});}
void DatabaseManager::backup_file(const std::filesystem::path& source,const std::filesystem::path& destination){db_call(rust::Model(10),"backup_file",{{"source",path_utf8(source)},{"destination",path_utf8(destination)}});}
Json DatabaseManager::migration_info()const{return db_call(model_,"migration");}
}
