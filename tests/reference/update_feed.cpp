#include "pulsetrace/update.hpp"
#include <windows.h>
#include <shlwapi.h>
#include <xmllite.h>
#include <memory>
#include <algorithm>
namespace reference_updates {
using namespace pulsetrace;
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
