#include "pulsetrace/update.hpp"
#include "pulsetrace/version.hpp"
#include <iostream>
namespace reference_updates {void receive(std::string,std::uint64_t,const std::atomic<bool>&,const std::function<void(const char*,std::size_t)>&);}
extern "C" void pt_update_receive(const std::uint8_t*,std::size_t,bool(*)(void*),bool(*)(const std::uint8_t*,std::size_t,void*),void(*)(bool,const std::uint8_t*,std::size_t,void*),void*);
namespace {
unsigned checks{};
struct Result{bool ok{};std::string error,body;std::exception_ptr failure;bool cancelled{},cancel_after_chunk{},reject_chunk{};};
Result native(const std::string& url,bool cancelled,std::uint64_t limit=2*1024*1024,bool cancel_after_chunk=false,bool reject_chunk=false){
 Result result;result.cancelled=cancelled;result.cancel_after_chunk=cancel_after_chunk;result.reject_chunk=reject_chunk;const auto request=pulsetrace::Json{{"url",url},{"version",pulsetrace::app_version},{"limit",limit}}.dump();
 pt_update_receive(reinterpret_cast<const std::uint8_t*>(request.data()),request.size(),
  [](void* context)noexcept{return !static_cast<Result*>(context)->cancelled;},
  [](const std::uint8_t* bytes,std::size_t length,void* context)noexcept{auto& result=*static_cast<Result*>(context);try{if(result.reject_chunk)return false;result.body.append(reinterpret_cast<const char*>(bytes),length);if(result.cancel_after_chunk)result.cancelled=true;return true;}catch(...){result.failure=std::current_exception();return false;}},
  [](bool ok,const std::uint8_t* bytes,std::size_t length,void* context)noexcept{auto& result=*static_cast<Result*>(context);try{result.ok=ok;result.error.assign(reinterpret_cast<const char*>(bytes),length);}catch(...){result.failure=std::current_exception();}},&result);
 if(result.failure)std::rethrow_exception(result.failure);return result;
}
}
int main(int argc,char** argv){try{
 for(const std::string url:{"","http://github.com/zhangchengxuv/PulseTrace/releases","https://example.invalid/x","https://github.com@evil.invalid/x","https://github.com/other/repo/releases","https://github.com:443/zhangchengxuv/PulseTrace/releases","https://release-assets.githubusercontent.com/invalid","https://github.com/zhangchengxuv/PulseTrace/releases.atom.evil"})for(bool cancelled:{false,true}){
  std::atomic<bool> cancel{cancelled};Result expected;try{reference_updates::receive(url,2048,cancel,[&](const char* bytes,std::size_t size){expected.body.append(bytes,size);});expected.ok=true;}catch(const std::exception& error){expected.error=error.what();}
  const auto actual=native(url,cancelled);++checks;if(actual.ok!=expected.ok||actual.error!=expected.error||actual.body!=expected.body)throw std::runtime_error("native transport policy mismatch");
 }
 const auto cancelled=native("https://api.github.com/repos/zhangchengxuv/PulseTrace/releases?per_page=100",true);++checks;if(cancelled.ok||cancelled.error!="Update cancelled"||!cancelled.body.empty())throw std::runtime_error("cancelled trusted request was not refused");
 if(argc>1&&std::string(argv[1])=="--live-read"){
  const auto observed=native("https://api.github.com/repos/zhangchengxuv/PulseTrace/releases?per_page=100",false);
  if(observed.ok){const auto json=pulsetrace::Json::parse(observed.body);if(!json.is_array())throw std::runtime_error("live API returned non-release document");std::cout<<"Live read-only GitHub HTTPS: JSON array received, bytes="<<observed.body.size()<<'\n';}
  else{std::cout<<"Live read-only GitHub HTTPS unavailable: "<<observed.error<<'\n';return 2;}
  const std::string url="https://api.github.com/repos/zhangchengxuv/PulseTrace/releases?per_page=100";
  const auto limited=native(url,false,16);if(limited.ok||limited.error!="Response exceeds expected size"||!limited.body.empty())throw std::runtime_error("live response cap failed before sink delivery");
  const auto stopped=native(url,false,2*1024*1024,true);if(stopped.ok||stopped.error!="Update cancelled"||stopped.body.empty())throw std::runtime_error("live cancellation between chunks failed");
  const auto rejected=native(url,false,2*1024*1024,false,true);if(rejected.ok||rejected.error!="Update transport sink failed"||!rejected.body.empty())throw std::runtime_error("live sink rejection failed");
  std::cout<<"Live response cap, between-chunk cancellation and sink rejection passed\n";
 }
 std::cout<<checks<<" native update transport policy checks passed\n";return 0;
}catch(const std::exception& error){std::cerr<<error.what()<<'\n';return 1;}}
