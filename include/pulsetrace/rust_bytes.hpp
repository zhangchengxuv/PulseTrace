#pragma once
#include "pulsetrace/json.hpp"
#include <cstdint>
#include <span>
#include <vector>
#include <functional>
#include <exception>
#include <stdexcept>
#include <filesystem>
namespace pulsetrace::rust {
extern "C" void pt_cloud_bytes(const std::uint8_t*,std::size_t,const std::uint8_t*,std::size_t,
 bool(*)(void*),void(*)(bool,const std::uint8_t*,std::size_t,void*),void*);
inline std::vector<unsigned char> bytes_call(const Json& params,std::span<const unsigned char> input={},const std::function<void()>& hook={}){
 struct Context{std::vector<unsigned char> bytes;bool ok{};std::exception_ptr error;const std::function<void()>& hook;};
 Context context{{},false,{},hook};const auto request=params.dump();
 pt_cloud_bytes(reinterpret_cast<const std::uint8_t*>(request.data()),request.size(),input.data(),input.size(),
  [](void* opaque)noexcept{auto& c=*static_cast<Context*>(opaque);try{if(c.hook)c.hook();return true;}catch(...){return false;}},
  [](bool ok,const std::uint8_t* bytes,std::size_t len,void* opaque)noexcept{auto& c=*static_cast<Context*>(opaque);try{c.ok=ok;c.bytes.assign(bytes,bytes+len);}catch(...){c.error=std::current_exception();}},&context);
 if(context.error)std::rethrow_exception(context.error);
 if(!context.ok)throw std::runtime_error(std::string(context.bytes.begin(),context.bytes.end()));
 return std::move(context.bytes);
}
inline std::string bytes_path(const std::filesystem::path& path){const auto s=path.u8string();return {s.begin(),s.end()};}
}
