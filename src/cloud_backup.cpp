#include "pulsetrace/cloud_backup.hpp"
#include "pulsetrace/rust_bytes.hpp"
#include "pulsetrace/version.hpp"
namespace pulsetrace {
namespace {
using Reply=void(*)(bool,unsigned,const std::uint8_t*,std::size_t,void*);
using Callback=void(*)(const std::uint8_t*,std::size_t,const std::uint8_t*,std::size_t,void*,Reply,void*);
extern "C" void* pt_cloud_service_new(const std::uint8_t*,std::size_t,void*,Callback);
extern "C" void pt_cloud_service_delete(void*);
extern "C" void pt_cloud_service_call(const void*,const std::uint8_t*,std::size_t,void(*)(bool,const std::uint8_t*,std::size_t,void*),void*);
}
struct CloudBackupService::Impl{
 std::function<std::filesystem::path()> capture;CloudTransport transport;std::atomic_bool cancel{};void* handle{};
 Impl(std::filesystem::path path,std::function<std::filesystem::path()> c,CloudTransport t,bool start):capture(std::move(c)),transport(std::move(t)){
  using Native=CloudResponse(*)(const CloudRequest&,std::atomic_bool&);
  const auto native=transport.target<Native>();
  const auto request=Json{{"path",rust::bytes_path(path)},{"version",app_version},{"start",start},{"native_transport",native&&*native==cloud_https_request}}.dump();
  handle=pt_cloud_service_new(reinterpret_cast<const std::uint8_t*>(request.data()),request.size(),this,
   [](const std::uint8_t* request,std::size_t size,const std::uint8_t* bytes,std::size_t len,void* opaque,Reply reply,void* context)noexcept{
    auto& self=*static_cast<Impl*>(opaque);try{
     const auto p=Json::parse(request,request+size);const auto operation=p.at("operation").get<std::string>();CloudBytes out;unsigned status{};
     if(operation=="cancel")self.cancel.store(p.at("value").get<bool>());
     else if(operation=="capture"){const auto path=rust::bytes_path(self.capture());out.assign(path.begin(),path.end());}
     else if(operation=="transport"){
      CloudBytes input;if(len)input.assign(bytes,bytes+len);
      auto response=self.transport({p.at("method"),p.at("url"),p.at("account"),p.at("password"),std::move(input),p.at("create_only"),p.at("depth")},self.cancel);
      status=response.status;out=std::move(response.body);
     }else throw std::runtime_error("CLOUD_UNKNOWN_OPERATION");
     reply(true,status,out.data(),out.size(),context);
    }catch(const std::exception& e){const std::string error=e.what();reply(false,0,reinterpret_cast<const std::uint8_t*>(error.data()),error.size(),context);}
     catch(...){constexpr char error[]="CLOUD_OPERATION_FAILED";reply(false,0,reinterpret_cast<const std::uint8_t*>(error),sizeof(error)-1,context);}
   });
  if(!handle)throw std::runtime_error("CLOUD_OPERATION_FAILED");
 }
 ~Impl(){pt_cloud_service_delete(handle);}
 Json call(const std::string& operation,const Json& params=Json::object())const{
  struct Result{bool ok{};std::string text;std::exception_ptr error;};Result result;const auto request=Json{{"operation",operation},{"params",params}}.dump();
  pt_cloud_service_call(handle,reinterpret_cast<const std::uint8_t*>(request.data()),request.size(),
   [](bool ok,const std::uint8_t* bytes,std::size_t len,void* opaque)noexcept{auto& out=*static_cast<Result*>(opaque);try{out.ok=ok;out.text.assign(reinterpret_cast<const char*>(bytes),len);}catch(...){out.error=std::current_exception();}},&result);
  if(result.error)std::rethrow_exception(result.error);if(!result.ok)throw std::runtime_error(result.text);return Json::parse(result.text);
 }
};
CloudBackupService::CloudBackupService(std::filesystem::path path,std::function<std::filesystem::path()> capture,CloudTransport transport,bool start):impl_(std::make_unique<Impl>(std::move(path),std::move(capture),std::move(transport),start)){}
CloudBackupService::~CloudBackupService(){stop();}
void CloudBackupService::stop(){impl_->call("stop");}
Json CloudBackupService::status()const{return impl_->call("cloud_status");}
Json CloudBackupService::command(const std::string& kind,const Json& params){return impl_->call(kind,params);}
}
