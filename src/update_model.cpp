#include "pulsetrace/update.hpp"
#include "pulsetrace/rust_json.hpp"
#include <windows.h>
#include <shlwapi.h>
#include <xmllite.h>
#include <memory>
#include <algorithm>
namespace pulsetrace {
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
std::string github_feed_version(const std::string &xml,const std::string &channel){
 if((channel!="stable"&&channel!="preview")||xml.empty()||xml.size()>2*1024*1024)throw std::runtime_error("Invalid release feed");
 const auto release=[](auto *p){if(p)p->Release();};
 std::unique_ptr<IStream,decltype(release)> stream(SHCreateMemStream(reinterpret_cast<const BYTE*>(xml.data()),static_cast<UINT>(xml.size())),release);
 IXmlReader *raw=nullptr;
 if(!stream||FAILED(CreateXmlReader(__uuidof(IXmlReader),reinterpret_cast<void**>(&raw),nullptr)))throw std::runtime_error("Release feed reader unavailable");
 std::unique_ptr<IXmlReader,decltype(release)> reader(raw,release);
 if(FAILED(reader->SetProperty(XmlReaderProperty_DtdProcessing,DtdProcessing_Prohibit))||FAILED(reader->SetProperty(XmlReaderProperty_MaxElementDepth,64))||FAILED(reader->SetInput(stream.get())))throw std::runtime_error("Invalid release feed");
 const auto value=[&]{const wchar_t *s=nullptr;UINT n=0;if(FAILED(reader->GetValue(&s,&n)))throw std::runtime_error("Invalid release feed value");return std::wstring(s,n);};
 std::string latest;bool feed=false,in_entry=false;XmlNodeType type;HRESULT status;
 while((status=reader->Read(&type))==S_OK){
  const wchar_t *name=nullptr,*ns=nullptr;UINT depth=0;reader->GetDepth(&depth);
  if(type!=XmlNodeType_Element&&type!=XmlNodeType_EndElement)continue;
  if(FAILED(reader->GetLocalName(&name,nullptr))||FAILED(reader->GetNamespaceUri(&ns,nullptr)))throw std::runtime_error("Invalid release feed node");
  const bool atom=std::wstring_view(ns)==L"http://www.w3.org/2005/Atom";
  if(depth==0){if(!atom||std::wstring_view(name)!=L"feed")throw std::runtime_error("Invalid release feed root");feed=true;}
  if(atom&&depth==1&&std::wstring_view(name)==L"entry")in_entry=type==XmlNodeType_Element;
  if(type!=XmlNodeType_Element||!atom||!in_entry||depth!=2||std::wstring_view(name)!=L"link")continue;
  std::wstring href,rel;
  if(reader->MoveToAttributeByName(L"href",nullptr)==S_OK){href=value();reader->MoveToElement();}
  if(reader->MoveToAttributeByName(L"rel",nullptr)==S_OK){rel=value();reader->MoveToElement();}
  const std::wstring prefix=L"https://github.com/zhangchengxuv/PulseTrace/releases/tag/v";
  if(rel!=L"alternate"||!href.starts_with(prefix))continue;
  const auto suffix=href.substr(prefix.size());if(std::any_of(suffix.begin(),suffix.end(),[](wchar_t c){return c>127;}))continue;
  const std::string version(suffix.begin(),suffix.end());
  try{const auto v=SemVersion::parse(version);if(channel=="stable"&&!v.pre.empty())continue;if(latest.empty()||v.compare(SemVersion::parse(latest))>0)latest=version;}catch(const std::invalid_argument &){continue;}
 }
 if(status!=S_FALSE||!feed||latest.empty())throw std::runtime_error("No verified version in release feed");
 return latest;
}
}
