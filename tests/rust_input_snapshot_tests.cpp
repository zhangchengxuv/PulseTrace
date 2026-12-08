#include "reference/input_snapshot_oracle.hpp"
#include "pulsetrace/rust_json.hpp"
#include <iostream>
using namespace pulsetrace;
extern "C" void pt_input_rows(void*,const MinuteAggregate*,std::size_t,const KeyboardMinute*,std::size_t,const std::array<MouseCounts,5>*,const MouseDiagnostics*,std::uint64_t,std::uint64_t,std::int64_t,std::int64_t,bool,void(*)(const std::uint8_t*,std::size_t,void*),void*);
namespace {std::uint64_t checks{};void same(const Json& a,const Json& b,const char* what){++checks;if(a!=b)throw std::runtime_error(what);}}
int main(){try{
 rust::Model model(13);pulsetrace_input_reference::SnapshotOracle original;MouseMonitor mouse;
 const auto drain=[&]{Json rows=Json::array();for(const auto& [key,row]:original.input_pending_)rows.push_back(row);original.input_pending_.clear();same(model.call("drain"),rows,"unhanded input snapshot parity");};
 original.clock=1750000000000LL;
 for(unsigned i=0;i<400;++i){
  original.clock+=i%61==0?8000000:i%41==0?-2000:997;
  original.active=i%13!=0;const auto minute=original.clock/60000;
  for(unsigned j=0;j<16;++j){const auto device=1+(i+j)%72,button=j%5;const auto tick=i*2000+j*10;
   mouse.consume({device,tick,minute,down_flags[button],0,static_cast<Source>((i+j)%source_count)});
   mouse.consume({device,tick+1,minute,up_flags[button],0,static_cast<Source>((i+j)%source_count)});
   mouse.consume({device,tick+2,minute,j%2?horizontal_wheel_flag:wheel_flag,static_cast<std::int16_t>(j%3?120:-120),Source::Unknown});
   original.keyboard_.consume(device,static_cast<std::uint16_t>(1+(i+j)%250),0,0x41,minute);
   original.keyboard_.consume(device,static_cast<std::uint16_t>(1+(i+j)%250),0,0x41,minute);
   original.keyboard_.consume(device,static_cast<std::uint16_t>(1+(i+j)%250),1,0x41,minute);
  }
  original.on_tick(mouse);const auto mice=mouse.query(std::max<std::int64_t>(0,minute-119),minute+1);const auto& keys=original.keyboard_.minutes();struct Response{std::string bytes;std::exception_ptr error;} response;
  pt_input_rows(model.native_handle(),mice.data(),mice.size(),keys.data(),keys.size(),&mouse.lifetime(),&mouse.diagnostics(),original.keyboard_.total(),original.keyboard_.state_capacity_events(),minute,original.clock,original.active,
   [](const std::uint8_t* bytes,std::size_t len,void* opaque)noexcept{auto& out=*static_cast<Response*>(opaque);try{out.bytes.assign(reinterpret_cast<const char*>(bytes),len);}catch(...){out.error=std::current_exception();}},&response);
  if(response.error)std::rethrow_exception(response.error);
  const auto result=Json::parse(response.bytes);same(result.at("ok"),true,"Rust snapshot succeeded");same(result.at("data").at("rows"),original.input_rows_,"input rows/coverage parity");same(result.at("data").at("patch"),original.state_,"input counters and diagnostics parity");
  if(i%17==0)drain();
  if(i%29==0){original.last_coverage_ms_=0;rust::pt_input_pause(model.native_handle(),false);}
  if(i%37==0)mouse=MouseMonitor();
  if(i%101==0){drain();original.coverage_.clear();original.last_coverage_ms_=0;original.input_pending_.clear();rust::pt_input_pause(model.native_handle(),true);}
 }
 drain();std::cout<<checks<<" Rust/C++ input snapshot checks passed\n";return 0;
 }catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
