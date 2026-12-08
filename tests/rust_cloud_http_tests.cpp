#include <winsock2.h>
#include <ws2tcpip.h>
#include "pulsetrace/cloud_backup.hpp"
#include <atomic>
#include <iostream>
#include <mutex>
#include <thread>
namespace pulsetrace::reference { CloudResponse cloud_https_request(const CloudRequest&,std::atomic_bool&); }
using namespace pulsetrace;
namespace {
unsigned checks{};
void check(bool value,const char* text){++checks;if(!value)throw std::runtime_error(text);}
template<class F>Json outcome(const CloudRequest& request,bool cancelled,F call){
 std::atomic_bool cancel=cancelled;
 try{const auto response=call(request,cancel);return {{"status",response.status},{"body",response.body}};}
 catch(const std::exception& error){return {{"error",error.what()}};}
}
void compare(const CloudRequest& request,bool cancelled){
 check(outcome(request,cancelled,cloud_https_request)==outcome(request,cancelled,reference::cloud_https_request),"HTTPS transport changed rejection/cancellation behavior");
}
struct InvalidTlsServer {
 SOCKET listener=INVALID_SOCKET;
 std::atomic_bool stopping{};
 std::thread worker;
 std::mutex mutex;
 std::vector<std::string> handshakes;
 unsigned short port{};
 InvalidTlsServer(){
  listener=socket(AF_INET,SOCK_STREAM,IPPROTO_TCP);check(listener!=INVALID_SOCKET,"TLS fixture socket");
  const BOOL exclusive=TRUE;setsockopt(listener,SOL_SOCKET,SO_EXCLUSIVEADDRUSE,reinterpret_cast<const char*>(&exclusive),sizeof(exclusive));
  sockaddr_in address{};address.sin_family=AF_INET;address.sin_addr.s_addr=htonl(INADDR_LOOPBACK);
  check(bind(listener,reinterpret_cast<sockaddr*>(&address),sizeof(address))==0,"TLS fixture bind");
  int size=sizeof(address);check(getsockname(listener,reinterpret_cast<sockaddr*>(&address),&size)==0,"TLS fixture address");port=ntohs(address.sin_port);
  check(listen(listener,4)==0,"TLS fixture listen");
  worker=std::thread([this]{
   while(!stopping.load()){
    WSAPOLLFD waiting{listener,POLLRDNORM,0};if(WSAPoll(&waiting,1,50)<=0)continue;
    const auto peer=accept(listener,nullptr,nullptr);if(peer==INVALID_SOCKET)continue;
    const DWORD timeout=2000;setsockopt(peer,SOL_SOCKET,SO_RCVTIMEO,reinterpret_cast<const char*>(&timeout),sizeof(timeout));
    char input[16384]{};const auto count=recv(peer,input,sizeof(input),0);
    if(count>0){std::lock_guard lock(mutex);handshakes.emplace_back(input,count);}
    constexpr char response[]="HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    send(peer,response,sizeof(response)-1,0);shutdown(peer,SD_BOTH);closesocket(peer);
   }
  });
 }
 ~InvalidTlsServer(){stopping=true;if(worker.joinable())worker.join();if(listener!=INVALID_SOCKET)closesocket(listener);}
};
}
int main(){try{
 for(const auto& url:{"","://","http://127.0.0.1/","ftp://127.0.0.1/","https://synthetic:only@127.0.0.1/","https://127.0.0.1/?q=fixture","https://127.0.0.1/#fragment","https:///"}){
  for(bool cancel:{false,true})compare({"GET",url,"synthetic","test-only-password",{},false,0},cancel);
 }
 for(const auto& method:{"GET","PUT","PROPFIND","MKCOL"})for(const unsigned depth:{0u,1u,2u})for(bool create:{false,true}){
  compare({method,"https://127.0.0.1/fixture","synthetic","test-only-password",{0,1,255},create,depth},true);
 }
 WSADATA startup{};check(WSAStartup(MAKEWORD(2,2),&startup)==0,"Winsock startup");
 {
  InvalidTlsServer server;
  const CloudRequest request{"GET","https://127.0.0.1:"+std::to_string(server.port)+"/fixture","synthetic","test-only-password",{},false,0};
  const auto native=outcome(request,false,cloud_https_request),old=outcome(request,false,reference::cloud_https_request);
  check(native==old&&native["error"]=="CLOUD_NETWORK_OR_TLS_FAILED","invalid TLS peer was accepted or changed error mapping");
  const auto owner=std::filesystem::weakly_canonical(std::filesystem::current_path());
  const auto directory=owner/("native-cloud-http-"+std::to_string(GetCurrentProcessId())+"-"+std::to_string(GetTickCount64()));
  check(!std::filesystem::exists(directory),"native service fixture already exists");
  struct Cleanup {
   std::filesystem::path directory,owner;
   ~Cleanup(){std::error_code error;const auto resolved=std::filesystem::weakly_canonical(directory,error);if(!error&&resolved.parent_path()==owner&&resolved.filename().wstring().starts_with(L"native-cloud-http-"))std::filesystem::remove_all(resolved,error);}
  } cleanup{directory,owner};
  {
   CloudBackupService service(directory,[]()->std::filesystem::path{throw std::runtime_error("connection test unexpectedly captured a snapshot");});
   service.command("cloud_configure",{{"enabled",true},{"server","https://127.0.0.1:"+std::to_string(server.port)+"/"},{"account","synthetic"},{"app_password","test-only-password"},{"encryption_password","test-only-encryption-password"}});
   service.command("cloud_test");
   const auto deadline=GetTickCount64()+15000;
   while(service.status().value("busy",false)&&GetTickCount64()<deadline)Sleep(10);
   const auto view=service.status();
   check(!view.value("busy",false)&&view["phase"]=="error"&&view["error"]=="CLOUD_NETWORK_OR_TLS_FAILED","default Rust service transport did not preserve native TLS failure");
  }
  std::lock_guard lock(server.mutex);
  check(server.handshakes.size()>=3,"native and default-service requests did not reach isolated TLS fixture");
  for(const auto& bytes:server.handshakes){
   check(!bytes.empty()&&static_cast<unsigned char>(bytes[0])==0x16,"HTTPS request did not begin with a TLS handshake");
   check(bytes.find("Authorization:")==std::string::npos&&bytes.find("test-only-password")==std::string::npos,"credentials leaked before TLS establishment");
  }
 }
 WSACleanup();std::cout<<checks<<" HTTPS compatibility and native TLS rejection checks passed\n";return 0;
}catch(const std::exception& error){std::cerr<<error.what()<<'\n';return 1;}}
