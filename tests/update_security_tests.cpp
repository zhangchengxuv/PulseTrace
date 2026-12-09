#include "pulsetrace/update.hpp"
#include <windows.h>
#include <fstream>
#include <iostream>
#include <vector>
#include <cstring>
static_assert(sizeof(IMAGE_DOS_HEADER)==64&&sizeof(IMAGE_NT_HEADERS64)==264);
namespace reference_updates {std::string sha256_file(const std::filesystem::path&);bool trusted_installer(const std::filesystem::path&,const std::string&);bool pe64_file(const std::filesystem::path&);}
extern "C" void pt_update_file(unsigned,const std::uint16_t*,std::size_t,const std::uint8_t*,std::size_t,void(*)(bool,const std::uint8_t*,std::size_t,void*),void*);
namespace {
unsigned checks{};
void check(bool value,const char* message){++checks;if(!value)throw std::runtime_error(message);}
template<class F>std::pair<bool,std::string> result(F f){try{return {true,f()};}catch(const std::exception& error){return {false,error.what()};}}
bool pe64(const std::filesystem::path& path){struct Reply{std::string bytes;std::exception_ptr error;} reply;const auto native=path.native();pt_update_file(2,reinterpret_cast<const std::uint16_t*>(native.data()),native.size(),nullptr,0,[](bool ok,const std::uint8_t* value,std::size_t len,void* context)noexcept{auto& reply=*static_cast<Reply*>(context);try{if(ok)reply.bytes.assign(reinterpret_cast<const char*>(value),len);}catch(...){reply.error=std::current_exception();}},&reply);if(reply.error)std::rethrow_exception(reply.error);return pulsetrace::Json::parse(reply.bytes).get<bool>();}
void write(const std::filesystem::path& file,const std::string& bytes){std::ofstream out(file,std::ios::binary);out.write(bytes.data(),bytes.size());if(!out)throw std::runtime_error("fixture write failed");}
}
int main(){try{
 const auto root=std::filesystem::absolute("data/tests/update-security-"+std::to_string(GetCurrentProcessId())+"-"+std::to_string(GetTickCount64()));std::filesystem::create_directories(root);
 for(std::size_t length:{0,1,3,65535,65536,65537,200003}){std::string bytes(length,'x');for(std::size_t i=0;i<length;++i)bytes[i]=static_cast<char>((i*37+11)%256);const auto file=root/std::filesystem::path(L"hash-\x6d4b\x8bd5.bin");write(file,bytes);check(pulsetrace::sha256_file(file)==reference_updates::sha256_file(file),"streaming SHA-256 native parity across chunk boundaries");}
 write(root/"abc.bin","abc");check(pulsetrace::sha256_file(root/"abc.bin")=="ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","SHA-256 known vector");
 const auto missing=root/"missing.exe";check(result([&]{return pulsetrace::sha256_file(missing);})==result([&]{return reference_updates::sha256_file(missing);}),"missing file error parity");
 std::vector<std::string> cases={"",std::string(63,'x'),std::string(64,'x')};
 for(int offset:{-1,0,63,64,128,1024*1024,1024*1024+1}){
  const auto size=offset>=64&&offset<=1024*1024?offset+264:400;std::string bytes(size,'\0');IMAGE_DOS_HEADER dos{};dos.e_magic=IMAGE_DOS_SIGNATURE;dos.e_lfanew=offset;std::memcpy(bytes.data(),&dos,sizeof(dos));
  if(offset>=64&&offset<=1024*1024){IMAGE_NT_HEADERS64 nt{};nt.Signature=IMAGE_NT_SIGNATURE;nt.FileHeader.Machine=IMAGE_FILE_MACHINE_AMD64;nt.OptionalHeader.Magic=IMAGE_NT_OPTIONAL_HDR64_MAGIC;std::memcpy(bytes.data()+offset,&nt,sizeof(nt));}
  cases.push_back(bytes);if(offset==128){auto truncated=bytes;truncated.pop_back();cases.push_back(truncated);auto bad=bytes;bad[0]='x';cases.push_back(bad);for(int at:{128,132,152}){bad=bytes;bad[at]='x';cases.push_back(bad);}}
 }
 for(const auto& bytes:cases){const auto file=root/"fixture.exe";write(file,bytes);check(pe64(file)==reference_updates::pe64_file(file),"PE64 native header, offset and truncation parity");for(const std::string pin:{std::string{},std::string(63,'0'),std::string(64,'0'),std::string(64,'X')}){const auto actual=pulsetrace::trusted_installer(file,pin);check(actual==reference_updates::trusted_installer(file,pin)&&!actual,"unsigned or malformed executable never gains install trust");}}
 check(!pe64(missing)&&!pulsetrace::trusted_installer(missing,std::string(64,'0')),"missing installer rejected");
 std::cout<<checks<<" native update file security checks passed\n";return 0;
}catch(const std::exception& error){std::cerr<<error.what()<<'\n';return 1;}}
