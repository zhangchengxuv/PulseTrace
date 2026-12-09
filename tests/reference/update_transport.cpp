#include "pulsetrace/update.hpp"
#include "pulsetrace/version.hpp"
#include <windows.h>
#include <winhttp.h>
#include <array>
namespace reference_updates {
using namespace pulsetrace;
std::wstring wide(const std::string &s){int n=MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,s.data(),static_cast<int>(s.size()),nullptr,0);if(n<=0)throw std::runtime_error("Invalid UTF-8 URL");std::wstring w(n,0);MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,s.data(),static_cast<int>(s.size()),w.data(),n);return w;}
std::string utf8(const std::wstring &s){int n=WideCharToMultiByte(CP_UTF8,0,s.data(),static_cast<int>(s.size()),nullptr,0,nullptr,nullptr);std::string r(n,0);WideCharToMultiByte(CP_UTF8,0,s.data(),static_cast<int>(s.size()),r.data(),n,nullptr,nullptr);return r;}
struct Internet {HINTERNET p{};explicit Internet(HINTERNET h):p(h){if(!p)throw std::runtime_error("WinHTTP error "+std::to_string(GetLastError()));}~Internet(){WinHttpCloseHandle(p);}Internet(const Internet&)=delete;};
using Sink=std::function<void(const char*,std::size_t)>;
void receive(std::string url,std::uint64_t limit,const std::atomic<bool> &cancel,const Sink &sink){
 Internet session(WinHttpOpen(L"PulseTrace/" PULSETRACE_VERSION,WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,WINHTTP_NO_PROXY_NAME,WINHTTP_NO_PROXY_BYPASS,0));
 WinHttpSetTimeouts(session.p,5000,5000,8000,8000);
 const auto deadline=GetTickCount64()+10*60*1000;
 for(int redirects=0;redirects<=5;redirects++){
  if(cancel)throw std::runtime_error("Update cancelled");if(!trusted_update_url(url,redirects>0))throw std::runtime_error("Untrusted update URL or redirect");
  const auto w=wide(url);URL_COMPONENTS parts{};parts.dwStructSize=sizeof(parts);parts.dwHostNameLength=parts.dwUrlPathLength=parts.dwExtraInfoLength=static_cast<DWORD>(-1);
  if(!WinHttpCrackUrl(w.c_str(),0,0,&parts)||parts.nScheme!=INTERNET_SCHEME_HTTPS||parts.nPort!=443)throw std::runtime_error("HTTPS required");
  const std::wstring host(parts.lpszHostName,parts.dwHostNameLength),path=std::wstring(parts.lpszUrlPath,parts.dwUrlPathLength)+std::wstring(parts.lpszExtraInfo,parts.dwExtraInfoLength);
  Internet connection(WinHttpConnect(session.p,host.c_str(),443,0));Internet request(WinHttpOpenRequest(connection.p,L"GET",path.c_str(),nullptr,WINHTTP_NO_REFERER,WINHTTP_DEFAULT_ACCEPT_TYPES,WINHTTP_FLAG_SECURE));
  DWORD policy=WINHTTP_OPTION_REDIRECT_POLICY_NEVER;WinHttpSetOption(request.p,WINHTTP_OPTION_REDIRECT_POLICY,&policy,sizeof(policy));
  const wchar_t *headers=L"Accept: application/json, application/octet-stream;q=0.9\r\n";
  if(!WinHttpSendRequest(request.p,headers,static_cast<DWORD>(-1),WINHTTP_NO_REQUEST_DATA,0,0,0)||!WinHttpReceiveResponse(request.p,nullptr))throw std::runtime_error("Network/proxy/TLS error "+std::to_string(GetLastError()));
  DWORD status=0,length=sizeof(status);WinHttpQueryHeaders(request.p,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,WINHTTP_HEADER_NAME_BY_INDEX,&status,&length,WINHTTP_NO_HEADER_INDEX);
  if(status==301||status==302||status==303||status==307||status==308){DWORD bytes=0;WinHttpQueryHeaders(request.p,WINHTTP_QUERY_LOCATION,WINHTTP_HEADER_NAME_BY_INDEX,nullptr,&bytes,WINHTTP_NO_HEADER_INDEX);if(!bytes||bytes>16384)throw std::runtime_error("Invalid update redirect");std::wstring location(bytes/sizeof(wchar_t),0);if(!WinHttpQueryHeaders(request.p,WINHTTP_QUERY_LOCATION,WINHTTP_HEADER_NAME_BY_INDEX,location.data(),&bytes,WINHTTP_NO_HEADER_INDEX))throw std::runtime_error("Missing redirect");location.resize(wcslen(location.c_str()));url=utf8(location);continue;}
  if(status!=200){
   wchar_t remaining[32]{};DWORD bytes=sizeof(remaining);
   const bool limited=status==429||(status==403&&WinHttpQueryHeaders(request.p,WINHTTP_QUERY_CUSTOM,L"X-RateLimit-Remaining",remaining,&bytes,WINHTTP_NO_HEADER_INDEX)&&std::wstring_view(remaining)==L"0");
   throw std::runtime_error(limited?"UPDATE_RATE_LIMITED: Release API quota exhausted; retry later or use the release page":"Release server HTTP "+std::to_string(status));
  }
  std::array<char,65536> buffer{};std::uint64_t total=0;DWORD read=0;
  do{if(cancel)throw std::runtime_error("Update cancelled");if(GetTickCount64()>deadline)throw std::runtime_error("Update request timed out");if(!WinHttpReadData(request.p,buffer.data(),static_cast<DWORD>(buffer.size()),&read))throw std::runtime_error("Download interrupted "+std::to_string(GetLastError()));total+=read;if(total>limit)throw std::runtime_error("Response exceeds expected size");if(read)sink(buffer.data(),read);}while(read);return;
 }
 throw std::runtime_error("Too many update redirects");
}
}
