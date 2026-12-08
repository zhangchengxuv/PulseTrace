#pragma once
#include "pulsetrace/core_service.hpp"
#include "pulsetrace/campus.hpp"
#include "pulsetrace/pending_store.hpp"
#include "pulsetrace/statistics_buckets.hpp"
#include <array>
#include <fstream>
#include <iomanip>
namespace pulsetrace_core_reference {
using namespace pulsetrace;
struct Monitor {
 Json data=Json::array(),view=Json::object(),rate=Json::array();
 Json rows()const{return data;}Json status()const{return view;}Json rates()const{return rate;}
 void configure(const Json&,bool){}void clear(bool=false){data=Json::array();}void set_secret(const std::string&){}
};
struct CoreOracle {
 std::filesystem::path data_;std::unique_ptr<MonthlyTrafficStore> monthly_;
 std::unique_ptr<Monitor> rankings_=std::make_unique<Monitor>(),usage_=std::make_unique<Monitor>(),music_=std::make_unique<Monitor>();
 std::atomic<bool> enabled_{},session_locked_{},suspended_{},quiescing_{},stopping_{};CaptureWindow capture_window_;
 std::atomic<unsigned> reset_generation_{};std::atomic<HWND> input_window_{};
 std::mutex mutex_;Json config_,state_,campus_rules_,input_rows_=Json::array(),network_rows_=Json::array(),network_events_=Json::array();
 Json unsaved_usage_=Json::array(),unsaved_rankings_=Json::array(),unsaved_batch_=Json::object(),unsaved_rows_=Json::array(),unsaved_events_=Json::array();
 std::string session_;std::uint64_t persistence_revision_{};bool clear_requested_{};std::map<std::string,std::string> ranking_icons_;
 bool capture_enabled()const{return enabled_&&!session_locked_&&!suspended_&&!quiescing_;}
 void on_flush_requested(){}void save_config(){}
 Json status()const{auto v=state_;v["config"]=config_;v["monitoring"]=enabled_.load();v["session_locked"]=session_locked_.load();v["suspended"]=suspended_.load();v["quiescing"]=quiescing_.load();v["collection_active"]=capture_enabled();return v;}
 Json execute(const Json&,DatabaseManager*);
};
}
