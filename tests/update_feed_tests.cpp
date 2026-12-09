#include "pulsetrace/update.hpp"
#include <iostream>
#include <vector>
namespace reference_updates {std::string github_feed_version(const std::string&,const std::string&);}
namespace {
unsigned checks{};
template<class F>std::pair<bool,std::string> result(F f){try{return {true,f()};}catch(const std::exception& error){return {false,error.what()};}}
std::string entry(const std::string& version,const std::string& rel="alternate") {return "<entry><link rel='"+rel+"' href='https://github.com/zhangchengxuv/PulseTrace/releases/tag/v"+version+"'/></entry>";}
std::string feed(const std::string& content) {return "<feed xmlns='http://www.w3.org/2005/Atom'>"+content+"</feed>";}
}
int main(){try{
 std::vector<std::string> cases={"","<feed>","<feed/>","<other xmlns='http://www.w3.org/2005/Atom'/>",feed(""),feed(entry("1.2.3")),feed(entry("1.2.3-rc.1")),feed(entry("1.2.3","enclosure")),feed(entry("01.2.3")),feed(entry("1.2.3")+entry("2.0.0-alpha")+entry("1.9.9")),feed(entry("999999999999999999999.0.0")+entry("10.0.0")),feed("<entry><link rel='alternate' href='https://example.invalid/v9.0.0'/></entry>"),feed("<entry xmlns='urn:untrusted'><link rel='alternate' href='https://github.com/zhangchengxuv/PulseTrace/releases/tag/v9.0.0'/></entry>"),feed("<!-- comment -->"+entry("1.2.3+test")),feed(entry("1.2.3")+"&unknown;"),"<!DOCTYPE feed [<!ENTITY local SYSTEM 'file:///C:/unavailable-fixture'>]>"+feed(entry("1.2.3")),std::string(2*1024*1024+1,'x')};
 for(int depth:{62,64,65,80}) {std::string nested;for(int i=0;i<depth;++i)nested+="<x>";nested+=entry("9.0.0");for(int i=0;i<depth;++i)nested+="</x>";cases.push_back(feed(nested));}
 const auto utf8=feed(entry("1.2.3"));std::string utf16="\xff\xfe";for(unsigned char c:utf8){utf16+=c;utf16+='\0';}cases.push_back(utf16);
 cases.push_back("\xef\xbb\xbf"+utf8);
 cases.push_back("<?xml version='1.0' encoding='ISO-8859-1'?>"+feed("<!-- \xe9 -->"+entry("1.2.3")));
 for(const auto& xml:cases)for(const std::string channel:{"stable","preview","invalid"}) {
  const auto expected=result([&]{return reference_updates::github_feed_version(xml,channel);});
  const auto actual=result([&]{return pulsetrace::github_feed_version(xml,channel);});
  ++checks;if(actual!=expected)throw std::runtime_error("feed result mismatch at case "+std::to_string(checks)+": expected "+expected.second+", got "+actual.second);
 }
 std::cout<<checks<<" native update feed parity checks passed\n";return 0;
}catch(const std::exception& error){std::cerr<<error.what()<<'\n';return 1;}}
