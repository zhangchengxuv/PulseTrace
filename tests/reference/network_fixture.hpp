#pragma once
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <iphlpapi.h>
#include <netioapi.h>
#include "pulsetrace/json.hpp"
#include <algorithm>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <vector>
namespace pulsetrace_network_reference::fixture {
using pulsetrace::Json;
inline Json observed;
inline void wide(const Json& value,wchar_t* out,std::size_t capacity){const auto text=value.get<std::string>();const auto n=MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,text.data(),static_cast<int>(text.size()),nullptr,0);std::wstring result(n,L' ');MultiByteToWideChar(CP_UTF8,0,text.data(),static_cast<int>(text.size()),result.data(),n);std::copy_n(result.begin(),std::min(result.size(),capacity-1),out);}
inline ULONG GetIfTable2(MIB_IF_TABLE2** out){
 const auto& input=observed.at("interfaces");const auto size=offsetof(MIB_IF_TABLE2,Table)+std::max<std::size_t>(1,input.size())*sizeof(MIB_IF_ROW2);
 *out=static_cast<MIB_IF_TABLE2*>(std::calloc(1,size));if(!*out)throw std::bad_alloc();(*out)->NumEntries=static_cast<ULONG>(input.size());
 for(std::size_t i=0;i<input.size();++i){const auto& r=input[i];auto& row=(*out)->Table[i];row.InterfaceLuid.Value=r.at("luid");row.InterfaceIndex=r.at("index");row.Type=r.at("type");row.OperStatus=r.at("up").get<bool>()?IfOperStatusUp:IfOperStatusDown;row.InterfaceAndOperStatusFlags.HardwareInterface=r.at("physical").get<bool>();row.InOctets=r.at("in_octets");row.OutOctets=r.at("out_octets");wide(r.at("name"),row.Alias,257);wide(r.at("description"),row.Description,257);if(r["mac"].is_array()){row.PhysicalAddressLength=static_cast<ULONG>(r["mac"].size());for(std::size_t j=0;j<std::min<std::size_t>(32,r["mac"].size());++j)row.PhysicalAddress[j]=r["mac"][j];}}
 return NO_ERROR;
}
inline void FreeMibTable(void* pointer){std::free(pointer);}
inline ULONGLONG GetTickCount64(){return observed.at("tick");}
inline void GetSystemTimeAsFileTime(FILETIME* out){const auto ticks=(observed.at("observed_ms").get<std::int64_t>()+11644473600000LL)*10000ULL;out->dwLowDateTime=static_cast<DWORD>(ticks);out->dwHighDateTime=static_cast<DWORD>(ticks>>32);}
inline ULONG GetAdaptersAddresses(ULONG,ULONG,void*,IP_ADAPTER_ADDRESSES* out,ULONG* size){
 const auto& input=observed.at("interfaces");if(input.empty())return ERROR_NO_DATA;
 if(*size<sizeof(IP_ADAPTER_ADDRESSES)){*size=sizeof(IP_ADAPTER_ADDRESSES);return ERROR_BUFFER_OVERFLOW;}
 static std::vector<IP_ADAPTER_ADDRESSES> adapters;static std::vector<IP_ADAPTER_UNICAST_ADDRESS> unicast;static std::vector<SOCKADDR> sockets;
 adapters.assign(input.size(),{});unicast.assign(input.size()*2,{});sockets.assign(input.size()*2,{});
 for(std::size_t i=0;i<input.size();++i){const auto& r=input[i];auto& adapter=adapters[i];adapter.IfIndex=r.at("index");adapter.Next=i+1<input.size()?&adapters[i+1]:nullptr;IP_ADAPTER_UNICAST_ADDRESS* tail=nullptr;
  for(unsigned family=0;family<2;++family)if(r.at(family?"ipv6_configured":"ipv4_configured").get<bool>()){auto& u=unicast[i*2+family];auto& s=sockets[i*2+family];s.sa_family=family?AF_INET6:AF_INET;u.Address.lpSockaddr=&s;u.Address.iSockaddrLength=sizeof(s);if(tail)tail->Next=&u;else adapter.FirstUnicastAddress=&u;tail=&u;}
 }*out=adapters[0];return NO_ERROR;
}
inline ULONG GetIpForwardTable2(ADDRESS_FAMILY,MIB_IPFORWARD_TABLE2** out){
 std::vector<const Json*> routes;for(const auto& r:observed.at("interfaces"))if(r.at("default_cost").get<std::uint64_t>()!=std::numeric_limits<std::uint64_t>::max())routes.push_back(&r);
 const auto size=offsetof(MIB_IPFORWARD_TABLE2,Table)+std::max<std::size_t>(1,routes.size())*sizeof(MIB_IPFORWARD_ROW2);*out=static_cast<MIB_IPFORWARD_TABLE2*>(std::calloc(1,size));if(!*out)throw std::bad_alloc();(*out)->NumEntries=static_cast<ULONG>(routes.size());
 for(std::size_t i=0;i<routes.size();++i){auto& r=(*out)->Table[i];r.InterfaceLuid.Value=routes[i]->at("luid");r.InterfaceIndex=routes[i]->at("index");r.ValidLifetime=1;r.Metric=routes[i]->at("default_cost");r.DestinationPrefix.Prefix.si_family=AF_INET;}return NO_ERROR;
}
inline void InitializeIpInterfaceEntry(MIB_IPINTERFACE_ROW* row){std::memset(row,0,sizeof(*row));}
inline ULONG GetIpInterfaceEntry(MIB_IPINTERFACE_ROW* row){row->Connected=TRUE;row->DisableDefaultRoutes=FALSE;row->Metric=0;return NO_ERROR;}
inline HRESULT CoInitializeEx(void*,DWORD){return E_FAIL;}
}
