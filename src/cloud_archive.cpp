#include "cloud_internal.hpp"
#include "pulsetrace/rust_bytes.hpp"
#include "pulsetrace/version.hpp"
namespace pulsetrace {
namespace cloud_detail {
CloudBytes protect(std::span<const unsigned char> bytes){return rust::bytes_call({{"operation","protect"}},bytes);}
CloudBytes unprotect(std::span<const unsigned char> bytes){return rust::bytes_call({{"operation","unprotect"}},bytes);}
std::string identity(){const auto out=rust::bytes_call({{"operation","identity"}});return {out.begin(),out.end()};}
bool safe_file(const std::string& name){return rust::bytes_call({{"operation","safe_file"},{"name",name}})==CloudBytes{'t','r','u','e'};}
void validate_database(const std::filesystem::path& path,bool main){rust::bytes_call({{"operation","validate_database"},{"path",rust::bytes_path(path)},{"main",main}});}
}
CloudBytes cloud_pack(const std::filesystem::path& path){return rust::bytes_call({{"operation","pack"},{"path",rust::bytes_path(path)},{"version",app_version}});}
Json cloud_unpack(std::span<const unsigned char> bytes,const std::filesystem::path& path){return Json::parse(rust::bytes_call({{"operation","unpack"},{"path",rust::bytes_path(path)}},bytes));}
Json cloud_apply_pending_restore(const std::filesystem::path& path,const std::function<void()>& hook){return Json::parse(rust::bytes_call({{"operation","apply"},{"path",rust::bytes_path(path)}},{},hook));}
}
