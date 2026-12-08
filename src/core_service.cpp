#include "pulsetrace/core_service.hpp"
#include "pulsetrace/statistics_buckets.hpp"
#include "pulsetrace/protocol.hpp"
#include "pulsetrace/version.hpp"
#include "pulsetrace/localization.hpp"
#include "pulsetrace/pending_store.hpp"
#include "pulsetrace/campus.hpp"
#include <fstream>
#include <iomanip>
#include <array>
#include <sstream>
#include <stdexcept>
#include <sqlite3.h>
extern "C" void pt_core_worker(const std::uint8_t*,std::size_t,
 void(*)(const std::uint8_t*,std::size_t,const std::uint8_t*,std::size_t,void*,void(*)(bool,unsigned,const std::uint8_t*,std::size_t,void*),void*),void*);
extern "C" void pt_input_rows(void*,const pulsetrace::MinuteAggregate*,std::size_t,const pulsetrace::KeyboardMinute*,std::size_t,
 const std::array<pulsetrace::MouseCounts,5>*,const pulsetrace::MouseDiagnostics*,std::uint64_t,std::uint64_t,std::int64_t,std::int64_t,bool,
 void(*)(const std::uint8_t*,std::size_t,void*),void*);
namespace pulsetrace {
namespace {
std::string path_utf8(const std::filesystem::path &path) {
    const auto text=path.u8string();return {text.begin(),text.end()};
}

} // namespace
CoreService::CoreService(std::filesystem::path data) : data_(std::filesystem::absolute(std::move(data)).lexically_normal()) {
    const auto settings=rust::Model(9).call("load",{{"directory",path_utf8(data_)}});
    config_=settings.at("config");const bool migrate=settings.at("migrate").get<bool>();
    std::string campus_rule_error;
    try{campus_rules_=load_campus_rules(data_);}catch(const std::exception &e){
        campus_rule_error=e.what();campus_rules_={{"format",1},{"portals",Json::array()}};
    }
    if(migrate)rust::Model(9).call("migrate",{{"directory",path_utf8(data_)},{"config",config_},{"now_ms",utc_now_ms()}});
    session_ = std::to_string(utc_now_ms()) + "-" + std::to_string(GetCurrentProcessId());
    rankings_=std::make_unique<TrafficRankings>(data_);
    usage_=std::make_unique<AppUsageMonitor>();
    music_=std::make_unique<MusicMonitor>();
    state_=rust::Model(14).call("initial",{{"session",session_},{"version",app_version},{"migrate",migrate}});
    if(!campus_rule_error.empty())state_["campus_rule_error"]=campus_rule_error;
}
CoreService::~CoreService() { stop(); }
void CoreService::start() {
    if(input_thread_.joinable()||worker_thread_.joinable())throw std::logic_error("Core already started");
    enabled_.store(config_.value("capture_on_launch", false));
    capture_window_.start.store(capture_clock());
    capture_window_.stop.store(enabled_.load() ? 0 : capture_clock());
    worker_thread_ = std::thread([this] { worker(); });
    input_thread_ = std::thread([this] {
        try {
            RawInputHost host({0, 1440, true, this});
            host.run();
        } catch (const std::exception &e) {
            disable_capture();
            std::lock_guard lock(mutex_);
            state_["input_error"] = e.what();
        }
        input_window_.store(nullptr);
        {
            std::lock_guard lock(mutex_);
            input_done_ = true;
            state_["input_ready"] = false;
        }
        wake_.notify_all();
    });
}
void CoreService::stop() {
    if (!input_thread_.joinable() && !worker_thread_.joinable()) {
        retry_final_flush();
        return;
    }
    stopping_.store(true);
    disable_capture();
    if (auto window = input_window_.load())
        PostMessageW(window, WM_CLOSE, 0, 0);
    if (input_thread_.joinable())
        input_thread_.join();
    else {
        std::lock_guard lock(mutex_);
        input_done_ = true;
    }
    wake_.notify_all();
    if (worker_thread_.joinable())
        worker_thread_.join();
}
void CoreService::retry_final_flush(){
 Json batch;{std::lock_guard lock(mutex_);batch=unsaved_batch_;}if(batch.empty())return;
 try{
  const auto result=rust::Model(14).call("retry_final",{{"directory",path_utf8(data_)},{"batch",batch}});
  std::lock_guard lock(mutex_);state_.update(result.at("patch"));if(result.at("cleared").get<bool>()){unsaved_batch_=Json::object();unsaved_rows_=Json::array();unsaved_events_=Json::array();unsaved_usage_=Json::array();unsaved_rankings_=Json::array();}
 }catch(const std::exception& error){std::lock_guard lock(mutex_);state_["storage_error"]=error.what();}
}

bool CoreService::flush_now(std::chrono::milliseconds timeout){const auto target=++flush_requested_;wake_.notify_all();std::unique_lock lock(mutex_);return wake_.wait_for(lock,timeout,[&]{return flush_completed_>=target||worker_done_;})&&flush_completed_>=target&&state_.value("storage_error","").empty();}
bool CoreService::prepare_stop(){
 quiescing_.store(true);std::int64_t unset=0;capture_window_.stop.compare_exchange_strong(unset,capture_clock());
 if(auto h=input_window_.load()){DWORD_PTR ignored{};SendMessageTimeoutW(h,WM_APP+18,0,0,SMTO_ABORTIFHUNG,1500,&ignored);}
 Json config;{std::lock_guard lock(mutex_);config=config_;}usage_->configure(config,false);music_->configure(config,false);
 if(!rankings_->quiesce(config))return false;
 return flush_now();
}
void CoreService::cancel_stop()noexcept{const bool was_quiescing=quiescing_.exchange(false);if(was_quiescing&&enabled_.load()&&!suspended_.load()){capture_window_.start.store(capture_clock());capture_window_.stop.store(0);}wake_.notify_all();}
void CoreService::on_power_suspended(bool suspended)noexcept{
 if(music_)music_->invalidate();
 if(suspended_.exchange(suspended)!=suspended)network_rebaseline_.store(true);keyboard_.reset_state();{std::lock_guard lock(mutex_);rust::pt_input_pause(input_snapshot_.native_handle(),false);}
 if(suspended){std::int64_t unset=0;capture_window_.stop.compare_exchange_strong(unset,capture_clock());}
 else if(enabled_.load()&&!quiescing_.load()){capture_window_.start.store(capture_clock());capture_window_.stop.store(0);}
 on_flush_requested();
}
void CoreService::on_ready(HWND window) noexcept {
    input_window_.store(window);
    {
        std::lock_guard lock(mutex_);
        state_["input_ready"] = true;
    }
    {std::lock_guard lock(mutex_);if(state_["input_error"].get<std::string>().starts_with("Raw Input registration unavailable"))state_["input_error"]="";}
    if (stopping_.load())
        PostMessageW(window, WM_CLOSE, 0, 0);
}
void CoreService::on_session_status(bool registered,unsigned long error)noexcept{try{std::lock_guard lock(mutex_);state_["session_notifications_ready"]=registered;state_["session_notification_error_code"]=error;}catch(...){}}
void CoreService::on_registration_error(unsigned long error)noexcept{try{std::lock_guard lock(mutex_);state_["input_ready"]=false;state_["input_error"]="Raw Input registration unavailable; Win32="+std::to_string(error);}catch(...){}}
void CoreService::on_keyboard(std::uintptr_t d, USHORT scan, USHORT flags, USHORT vk,
                              std::int64_t minute) noexcept {
    if (keyboard_generation_ != reset_generation_.load()) {
        keyboard_.reset_state();
        keyboard_generation_ = reset_generation_.load();
    }
    keyboard_.consume(d, scan, flags, vk, minute);
}
void CoreService::on_input_metrics(std::uint64_t mouse, std::uint64_t keyboard,
                                   std::uint64_t errors) noexcept {
    try {
        std::lock_guard lock(mutex_);
        state_["mouse_packets"] = mouse;
        state_["keyboard_packets"] = keyboard;
        state_["raw_read_errors"] = errors;
        if (errors) {
            state_["input_warning"] = "Raw Input read errors: " + std::to_string(errors);
        }
    } catch (...) {
        disable_capture();
    }
}
void CoreService::on_tick(const MouseMonitor& mouse)noexcept{
 try{
  const auto minute=utc_now_ms()/60000,now=utc_now_ms();
  const auto mice=mouse.query(std::max<std::int64_t>(0,minute-119),minute+1);
  const auto& keys=keyboard_.minutes();struct Reply{std::string bytes;std::exception_ptr error;} reply;
  std::lock_guard lock(mutex_);
  pt_input_rows(input_snapshot_.native_handle(),mice.data(),mice.size(),keys.data(),keys.size(),&mouse.lifetime(),&mouse.diagnostics(),keyboard_.total(),keyboard_.state_capacity_events(),minute,now,capture_enabled(),
   [](const std::uint8_t* bytes,std::size_t len,void* opaque)noexcept{auto& reply=*static_cast<Reply*>(opaque);try{reply.bytes.assign(reinterpret_cast<const char*>(bytes),len);}catch(...){reply.error=std::current_exception();}},&reply);
  if(reply.error)std::rethrow_exception(reply.error);
  const auto result=Json::parse(reply.bytes);if(!result.at("ok").get<bool>())throw std::runtime_error(result.at("error"));
  input_rows_=result.at("data").at("rows");state_.update(result.at("data").at("patch"));
 }catch(const std::exception& error){disable_capture();std::lock_guard lock(mutex_);state_["input_error"]=error.what();}
}

Json CoreService::status()const{
 std::lock_guard lock(mutex_);
 return rust::Model(14).call("status",{{"state",state_},{"config",config_},{"flags",{{"enabled",enabled_.load()},{"locked",session_locked_.load()},{"suspended",suspended_.load()},{"quiescing",quiescing_.load()}}}});
}
Json CoreService::zen_sample()const{
 Json base;{std::lock_guard lock(mutex_);base=rust::Model(14).call("zen_base",{{"state",state_},{"config",config_},{"now_ms",utc_now_ms()},{"flags",{{"enabled",enabled_.load()},{"locked",session_locked_.load()},{"suspended",suspended_.load()},{"quiescing",quiescing_.load()},{"worker_done",worker_done_}}}});}
 if(base.at("music").get<bool>())return rust::Model(14).call("zen_track",{{"sample",base.at("sample")},{"status",music_->status()}});
 return base.at("sample");
}
Json CoreService::campus_portal_context()const{
 std::lock_guard lock(mutex_);return rust::Model(14).call("portal_context",{{"config",config_},{"rules",campus_rules_}});
}

void CoreService::request(Json request, std::function<void(Json)> reply) {
    validate_request(request);
    if (request["type"] == "get_status") {
        reply({{"type", "response"},
               {"request_id", request["request_id"]},
               {"ok", true},
               {"data", status()},
               {"error", nullptr}});
        return;
    }
    std::lock_guard lock(mutex_);
    if (worker_done_)
        throw std::runtime_error("Storage worker stopped: " + state_.value("storage_error", ""));
    if (requests_.size() >= 32)
        throw std::runtime_error("Request queue busy");
    requests_.emplace_back(std::move(request), std::move(reply));
    wake_.notify_one();
}
void CoreService::save_campus_snapshot(Json snapshot, std::function<void(Json)> reply){
    std::lock_guard lock(mutex_);
    if(worker_done_)throw std::runtime_error("Storage worker stopped: "+state_.value("storage_error",""));
    if(requests_.size()>=32)throw std::runtime_error("Request queue busy");
    requests_.emplace_back(Json{{"type","save_campus_snapshot"},{"request_id",0u},{"params",std::move(snapshot)}},std::move(reply));
    wake_.notify_one();
}
void CoreService::on_reset() noexcept {
    try {
        keyboard_ = KeyboardMonitor();


        std::lock_guard lock(mutex_);
        input_rows_ = Json::array();
        rust::pt_input_pause(input_snapshot_.native_handle(),true);
        state_["mouse_clicks_session"] = 0;
        state_["keyboard_presses_session"] = 0;
    } catch (...) {
        disable_capture();
    }
}

Json CoreService::native_call(const std::string& operation,const Json& p){
 auto& core=*this;Json value;
   if(operation=="rows"){
    const auto kind=p.at("kind").get<std::string>();value=kind=="music"?core.music_->rows():kind=="usage"?core.usage_->rows():core.rankings_->rows();
   }else if(operation=="status"){
    const auto kind=p.at("kind").get<std::string>();value=kind=="core"?core.status():kind=="music"?core.music_->status():kind=="usage"?core.usage_->status():core.rankings_->status();
   }else if(operation=="rates")value=core.rankings_->rates();
   else if(operation=="flush")core.on_flush_requested();
   else if(operation=="rules"){
    std::lock_guard lock(core.mutex_);core.campus_rules_=p.at("rules");if(p.value("clear_error",false))core.state_["campus_rule_error"]="";core.state_["campus_rule_updated_ms"]=utc_now_ms();
   }else if(operation=="rule_error"){std::lock_guard lock(core.mutex_);core.state_["campus_rule_error"]=p.at("error");}
   else if(operation=="secret")core.rankings_->set_secret(p.at("secret"));
   else if(operation=="clear_domains"){core.rankings_->clear(true);core.unsaved_rankings_=p.at("retained");}
   else if(operation=="cached_icon"){
    const auto key=p.at("cache").get<std::string>();const auto found=core.ranking_icons_.find(key);if(found!=core.ranking_icons_.end())value=found->second;
   }else if(operation=="icon"){
    value=application_icon(p.at("path"));if(p.contains("cache")){if(core.ranking_icons_.size()>=128)core.ranking_icons_.clear();core.ranking_icons_[p.at("cache")]=value;}
   }else if(operation=="monitor"){
    const bool active=p.at("active");++core.reset_generation_;if(auto h=core.input_window_.load())PostMessageW(h,WM_APP+16,0,0);
    if(active){core.capture_window_.start.store(capture_clock());core.capture_window_.stop.store(0);}else core.capture_window_.stop.store(capture_clock());
    core.enabled_.store(active);core.rankings_->configure(core.config_,active&&!core.session_locked_.load());core.usage_->configure(core.config_,active&&!core.session_locked_.load());core.music_->configure(core.config_,active&&!core.session_locked_.load()&&!core.suspended_.load()&&!core.quiescing_.load());value=core.status();
   }else if(operation=="configure"){
    std::lock_guard lock(core.mutex_);core.config_=p.at("config");core.rankings_->configure(core.config_,core.enabled_.load()&&!core.session_locked_.load());core.usage_->configure(core.config_,core.enabled_.load()&&!core.session_locked_.load());core.music_->configure(core.config_,core.capture_enabled());
   }else if(operation=="reset_input"){
    if(auto h=core.input_window_.load()){DWORD_PTR result{};if(!SendMessageTimeoutW(h,WM_APP+17,0,0,SMTO_ABORTIFHUNG,3000,&result)||!result)throw std::runtime_error("Input reset did not complete; database preserved");}
   }else if(operation=="clear"){
    core.session_=p.at("session");{std::lock_guard lock(core.mutex_);core.state_["session"]=core.session_;core.unsaved_batch_=Json::object();}
    core.rankings_->clear(false);core.usage_->clear();core.music_->clear();core.unsaved_usage_=Json::array();
    {std::lock_guard lock(core.mutex_);core.unsaved_rows_=Json::array();core.unsaved_events_=Json::array();core.unsaved_rankings_=Json::array();core.state_["pending_retry_rows"]=0;}core.clear_requested_=true;
   }else throw std::runtime_error("Unsupported native core operation");
 return value;
}
Json CoreService::native_context(bool database_available)const{
 Json env;
 {std::lock_guard lock(mutex_);env={{"config",config_},{"state",state_},{"rules",campus_rules_},{"input",input_rows_},{"unsaved_rankings",unsaved_rankings_}};}
 env["database_available"]=database_available;env["directory"]=path_utf8(data_);env["session"]=session_;env["now_ms"]=utc_now_ms();env["tick"]=GetTickCount64();env["pid"]=GetCurrentProcessId();env["generation"]=reset_generation_.load();
 env["enabled"]=enabled_.load();env["quiescing"]=quiescing_.load();env["stopping"]=stopping_.load();
 return env;
}
void CoreService::worker(){
 using Reply=void(*)(bool,unsigned,const std::uint8_t*,std::size_t,void*);
 struct Context{
  CoreService* core;NetworkMonitor network;std::deque<std::pair<Json,std::function<void(Json)>>> requests;
  explicit Context(CoreService* p):core(p),network(&p->capture_window_){}
 } context(this);
 const auto directory=path_utf8(data_);
 pt_core_worker(reinterpret_cast<const std::uint8_t*>(directory.data()),directory.size(),
  [](const std::uint8_t* input,std::size_t len,const std::uint8_t*,std::size_t,void* opaque,Reply reply,void* output)noexcept{
   auto& context=*static_cast<Context*>(opaque);auto& core=*context.core;
   try{
    const auto request=Json::parse(input,input+len);const auto operation=request.at("operation").get<std::string>();const auto& p=request.at("params");Json value;
    if(operation=="worker_wait"){
     std::unique_lock lock(core.mutex_);core.wake_.wait_for(lock,std::chrono::seconds(1),[&]{return !core.requests_.empty()||core.flush_requested_.load()>core.flush_completed_||(core.stopping_.load()&&core.input_done_);});
     context.requests.clear();context.requests.swap(core.requests_);Json requests=Json::array(),rows=Json::array();for(const auto& request:context.requests)requests.push_back(request.first);rows=core.input_snapshot_.call("drain");
     value={{"config",core.config_},{"session",core.session_},{"rows",std::move(rows)},{"done",core.stopping_.load()&&core.input_done_},{"requested",core.flush_requested_.load()},{"completed",core.flush_completed_},{"requests",std::move(requests)}};
    }else if(operation=="worker_configure"){
     const bool collecting=core.capture_enabled();const auto& config=p.at("config");core.rankings_->configure(config,collecting);core.usage_->configure(config,collecting);core.music_->configure(config,collecting);
     if(p.at("done").get<bool>()){core.rankings_->stop();core.usage_->stop();core.music_->stop();}
    }else if(operation=="worker_network"){
     if(core.network_rebaseline_.exchange(false))context.network.reset_baseline();
     auto sample=context.network.sample(utc_now_ms()/60000,core.enabled_.load()&&!core.suspended_.load()&&!core.quiescing_.load(),p.value("network_interface",""));
     value={{"rows",std::move(sample.rows)},{"events",std::move(sample.events)},{"status",std::move(sample.status)}};
    }else if(operation=="worker_publish"){
     std::lock_guard lock(core.mutex_);const auto& patch=p.at("patch");for(auto it=patch.begin();it!=patch.end();++it)core.state_[it.key()]=it.value();
     const auto& unsaved=p.at("unsaved");if(unsaved.is_object()){
      if(unsaved.contains("batch"))core.unsaved_batch_=unsaved["batch"];if(unsaved.contains("rows"))core.unsaved_rows_=unsaved["rows"];if(unsaved.contains("events"))core.unsaved_events_=unsaved["events"];if(unsaved.contains("usage"))core.unsaved_usage_=unsaved["usage"];if(unsaved.contains("rankings"))core.unsaved_rankings_=unsaved["rankings"];
     }
    }else if(operation=="worker_persisted"){
     const auto floor=p.at("floor").get<std::int64_t>();core.music_->persisted_before(floor);core.usage_->persisted_before(floor);core.rankings_->persisted_before(floor);
    }else if(operation=="worker_flushed"){
     {std::lock_guard lock(core.mutex_);core.flush_completed_=p.at("requested").get<std::uint64_t>();}core.wake_.notify_all();
    }else if(operation=="worker_reply"){
     const auto index=p.at("index").get<std::size_t>();if(index>=context.requests.size())throw std::runtime_error("Invalid core callback index");try{context.requests[index].second(p.at("response"));}catch(...){}
    }else if(operation=="worker_env")value=core.native_context(p.at("database_available"));
    else if(operation=="worker_clear"){
     value=core.clear_requested_;if(core.clear_requested_){context.network=NetworkMonitor(&core.capture_window_);core.clear_requested_=false;}
    }else if(operation=="worker_done"){
     {std::lock_guard lock(core.mutex_);core.worker_done_=true;core.state_["worker_stopped"]=true;
      for(auto& [request,callback]:core.requests_)try{auto response=p.at("response");response["request_id"]=request.value("request_id",Json(nullptr));callback(std::move(response));}catch(...){}core.requests_.clear();
     }core.wake_.notify_all();
    }else value=core.native_call(operation,p);
    const auto result=value.dump();reply(true,0,reinterpret_cast<const std::uint8_t*>(result.data()),result.size(),output);
   }catch(const std::exception& e){const std::string error=e.what();reply(false,0,reinterpret_cast<const std::uint8_t*>(error.data()),error.size(),output);}
    catch(...){constexpr char error[]="Native core worker operation failed";reply(false,0,reinterpret_cast<const std::uint8_t*>(error),sizeof(error)-1,output);}
  },&context);
}

} // namespace pulsetrace
