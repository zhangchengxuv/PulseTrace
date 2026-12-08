#include "pulsetrace/cloud_backup.hpp"
#include <exception>
#include <stdexcept>
namespace pulsetrace {
namespace {
extern "C" void pt_cloud_https(const std::uint8_t*,std::size_t,const std::uint8_t*,std::size_t,
 bool(*)(void*),void(*)(bool,unsigned,const std::uint8_t*,std::size_t,void*),void*);
}
CloudResponse cloud_https_request(const CloudRequest& request,std::atomic_bool& cancel){
 struct Context{std::atomic_bool& cancel;CloudResponse response;bool ok{};std::exception_ptr error;};
 Context result{cancel,{},false,{}};
 const auto params=Json{{"method",request.method},{"url",request.url},{"account",request.account},
   {"password",request.password},{"create_only",request.create_only},{"depth",request.depth}}.dump();
 pt_cloud_https(reinterpret_cast<const std::uint8_t*>(params.data()),params.size(),request.body.data(),request.body.size(),
  [](void* opaque)noexcept{return !static_cast<Context*>(opaque)->cancel.load();},
  [](bool ok,unsigned status,const std::uint8_t* bytes,std::size_t len,void* opaque)noexcept{
   auto& out=*static_cast<Context*>(opaque);
   try{out.ok=ok;out.response.status=status;if(len)out.response.body.assign(bytes,bytes+len);}
   catch(...){out.error=std::current_exception();}
  },&result);
 if(result.error)std::rethrow_exception(result.error);
 if(!result.ok)throw std::runtime_error(std::string(result.response.body.begin(),result.response.body.end()));
 return std::move(result.response);
}
}
