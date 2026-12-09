#include "pulsetrace/update.hpp"
#include "pulsetrace/rust_json.hpp"
#include <exception>
namespace pulsetrace {
extern "C" void pt_update_feed(const std::uint8_t*,std::size_t,const std::uint8_t*,std::size_t,void(*)(bool,const std::uint8_t*,std::size_t,void*),void*);
namespace {
Json update_call(const char* operation,Json params){return rust::Model(3).call(operation,std::move(params));}
Json asset_json(const UpdateAsset& a){return {{"source",a.source},{"version",a.version},{"name",a.name},{"url",a.url},
 {"checksum_url",a.checksum_url},{"sha256",a.sha256},{"notes",a.notes},{"page",a.page},{"size",a.size},{"latency_ms",a.latency_ms}};}
UpdateAsset asset_from(const Json& a){return {a.at("source"),a.at("version"),a.at("name"),a.at("url"),a.at("checksum_url"),a.at("sha256"),a.at("notes"),a.at("page"),a.at("size"),a.at("latency_ms")};}
}
SemVersion SemVersion::parse(std::string text){const auto r=update_call("parse",{{"text",text}});return {r.at("numbers").get<std::vector<std::string>>(),r.at("pre").get<std::vector<std::string>>()};}
int SemVersion::compare(const SemVersion& other)const{return update_call("compare",{{"a",{{"numbers",numbers},{"pre",pre}}},{"b",{{"numbers",other.numbers},{"pre",other.pre}}}}).get<int>();}
std::optional<UpdateAsset> github_release(const Json& releases,const std::string& channel){const auto r=update_call("github_release",{{"releases",releases},{"channel",channel}});if(r.is_null())return {};return asset_from(r);}
std::optional<UpdateAsset> gitee_release(const Json& releases,const std::string& channel,const std::function<Json(std::int64_t)>& attachments){
 const auto release=update_call("gitee_latest",{{"releases",releases},{"channel",channel}});if(release.is_null())return {};
 const auto id=release.at("id").get<std::int64_t>();if(id<=0)throw std::runtime_error("Invalid Gitee release ID");
 return asset_from(update_call("gitee_asset",{{"release",release},{"files",attachments(id)}}));
}
std::string parse_checksum(const std::string& text,const std::string& filename){return update_call("checksum",{{"text",text},{"filename",filename}}).get<std::string>();}
std::vector<UpdateAsset> choose_updates(std::vector<UpdateAsset> assets,const std::string& current){
 Json rows=Json::array();for(const auto& a:assets)rows.push_back(asset_json(a));
 std::vector<UpdateAsset> out;for(const auto& a:update_call("choose",{{"assets",rows},{"current",current}}))out.push_back(asset_from(a));return out;
}
bool trusted_update_url(const std::string& url,bool redirect){return update_call("trusted_url",{{"url",url},{"redirect",redirect}}).get<bool>();}
std::string github_feed_version(const std::string& xml,const std::string& channel){
 struct Reply{bool ok{};std::string value;std::exception_ptr error;} reply;
 pt_update_feed(reinterpret_cast<const std::uint8_t*>(channel.data()),channel.size(),reinterpret_cast<const std::uint8_t*>(xml.data()),xml.size(),
  [](bool ok,const std::uint8_t* bytes,std::size_t len,void* context)noexcept{auto& out=*static_cast<Reply*>(context);try{out.ok=ok;out.value.assign(reinterpret_cast<const char*>(bytes),len);}catch(...){out.error=std::current_exception();}},&reply);
 if(reply.error)std::rethrow_exception(reply.error);
 if(!reply.ok)throw std::runtime_error(reply.value);
 return reply.value;
}
}
