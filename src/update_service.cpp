#include "pulsetrace/update.hpp"
#include "pulsetrace/version.hpp"
#include <exception>
#include <stdexcept>
#ifndef PULSETRACE_PUBLISHER_SHA256
#define PULSETRACE_PUBLISHER_SHA256 ""
#endif
namespace pulsetrace {
extern "C" {
using UpdateChunk=bool(*)(const std::uint8_t*,std::size_t,void*);
using UpdateReply=void(*)(bool,const std::uint8_t*,std::size_t,void*);
using UpdateTransport=void(*)(const std::uint8_t*,std::size_t,void*,UpdateChunk,void*,UpdateReply,void*);
void* pt_update_service_new(const std::uint16_t*,std::size_t,const std::uint8_t*,std::size_t,void*,UpdateTransport);
void pt_update_service_delete(void*);
void pt_update_service_call(const void*,const std::uint8_t*,std::size_t,UpdateReply,void*);
void pt_update_file(unsigned,const std::uint16_t*,std::size_t,const std::uint8_t*,std::size_t,UpdateReply,void*);
}
namespace {
Json update_file(unsigned operation,const std::filesystem::path& path,const std::string& pin={}){
 struct Reply{bool ok{};std::string bytes;std::exception_ptr error;} reply;const auto native=path.native();
 pt_update_file(operation,reinterpret_cast<const std::uint16_t*>(native.data()),native.size(),reinterpret_cast<const std::uint8_t*>(pin.data()),pin.size(),
  [](bool ok,const std::uint8_t* bytes,std::size_t len,void* context)noexcept{auto& out=*static_cast<Reply*>(context);try{out.ok=ok;out.bytes.assign(reinterpret_cast<const char*>(bytes),len);}catch(...){out.error=std::current_exception();}},&reply);
 if(reply.error)std::rethrow_exception(reply.error);
 if(!reply.ok)throw std::runtime_error(reply.bytes);
 return Json::parse(reply.bytes);
}
}
std::string sha256_file(const std::filesystem::path& file){return update_file(0,file).get<std::string>();}
bool trusted_installer(const std::filesystem::path& file,const std::string& pin){return update_file(1,file,pin).get<bool>();}
struct UpdateService::Impl {
 std::filesystem::path root;Transport transport;std::atomic<bool> cancelled{false};void* handle{};
 Impl(std::filesystem::path path,Transport network):root(std::move(path)),transport(std::move(network)){
  const auto native=root.native();const auto params=Json{{"version",app_version},{"pin",PULSETRACE_PUBLISHER_SHA256},{"native_transport",!transport}}.dump();
  handle=pt_update_service_new(reinterpret_cast<const std::uint16_t*>(native.data()),native.size(),reinterpret_cast<const std::uint8_t*>(params.data()),params.size(),this,foreign);
  if(!handle)throw std::runtime_error("Rust update service unavailable");
 }
 ~Impl(){cancelled=true;if(handle)pt_update_service_delete(handle);}
 static void foreign(const std::uint8_t* bytes,std::size_t length,void* context,UpdateChunk sink,void* sink_context,UpdateReply reply,void* reply_context)noexcept{
  try{auto& self=*static_cast<Impl*>(context);const auto p=Json::parse(bytes,bytes+length);const auto operation=p.at("operation").get<std::string>();
   if(operation=="begin")self.cancelled=false;
   else if(operation=="cancel")self.cancelled=true;
   else if(operation=="read"){
    if(!self.transport)throw std::runtime_error("Update transport unavailable");
    self.transport(p.at("url"),p.at("limit"),self.cancelled,[&](const char* bytes,std::size_t size){if(!sink(reinterpret_cast<const std::uint8_t*>(bytes),size,sink_context))throw std::runtime_error("Update transport sink failed");});
   }else throw std::runtime_error("Invalid update transport operation");
   reply(true,nullptr,0,reply_context);
  }catch(const std::exception& error){const std::string message=error.what();reply(false,reinterpret_cast<const std::uint8_t*>(message.data()),message.size(),reply_context);}
  catch(...){constexpr char message[]="Update transport failed";reply(false,reinterpret_cast<const std::uint8_t*>(message),sizeof(message)-1,reply_context);}
 }
 Json call(const char* operation,Json params=Json::object())const{
  struct Reply{bool ok{};std::string bytes;std::exception_ptr failure;} reply;const auto request=Json{{"operation",operation},{"params",std::move(params)}}.dump();
  pt_update_service_call(handle,reinterpret_cast<const std::uint8_t*>(request.data()),request.size(),
   [](bool ok,const std::uint8_t* bytes,std::size_t size,void* context)noexcept{auto& reply=*static_cast<Reply*>(context);try{reply.ok=ok;reply.bytes.assign(reinterpret_cast<const char*>(bytes),size);}catch(...){reply.failure=std::current_exception();}},&reply);
  if(reply.failure)std::rethrow_exception(reply.failure);
  if(!reply.ok)throw std::runtime_error(reply.bytes);
  return Json::parse(reply.bytes);
 }
};
UpdateService::UpdateService(std::filesystem::path data,Transport transport):impl_(std::make_unique<Impl>(std::move(data),std::move(transport))){}
UpdateService::~UpdateService()=default;
Json UpdateService::status()const{return impl_->call("status");}
void UpdateService::check(std::string channel,std::string source){if((channel!="stable"&&channel!="preview")||(source!="auto"&&source!="github"&&source!="gitee"))throw std::invalid_argument("Invalid update source/channel");impl_->call("check",{{"channel",channel},{"source",source}});}
void UpdateService::download(){impl_->call("download");}
void UpdateService::cancel(){impl_->cancelled=true;impl_->call("cancel");}
std::filesystem::path UpdateService::verified_installer()const{const auto name=impl_->call("verified_installer").get<std::string>();return impl_->root/"updates"/std::filesystem::path(std::u8string(name.begin(),name.end()));}
std::string UpdateService::release_page()const{return impl_->call("release_page").get<std::string>();}
}
