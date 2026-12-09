#include "pulsetrace/update.hpp"
#include <windows.h>
#include <wintrust.h>
#include <softpub.h>
#include <wincrypt.h>
#include <bcrypt.h>
#include <array>
#include <fstream>
#include <iomanip>
#include <sstream>
namespace reference_updates {
namespace {
std::string hex(const BYTE *bytes,std::size_t size){std::ostringstream o;for(std::size_t i=0;i<size;i++)o<<std::hex<<std::setw(2)<<std::setfill('0')<<static_cast<unsigned>(bytes[i]);return o.str();}
bool pe64(const std::filesystem::path &file){std::ifstream in(file,std::ios::binary);IMAGE_DOS_HEADER dos{};in.read(reinterpret_cast<char*>(&dos),sizeof(dos));if(!in||dos.e_magic!=IMAGE_DOS_SIGNATURE||dos.e_lfanew<64||dos.e_lfanew>1024*1024)return false;in.seekg(dos.e_lfanew);IMAGE_NT_HEADERS64 nt{};in.read(reinterpret_cast<char*>(&nt),sizeof(nt));return in&&nt.Signature==IMAGE_NT_SIGNATURE&&nt.FileHeader.Machine==IMAGE_FILE_MACHINE_AMD64&&nt.OptionalHeader.Magic==IMAGE_NT_OPTIONAL_HDR64_MAGIC;}
}
std::string sha256_file(const std::filesystem::path &file){
 BCRYPT_ALG_HANDLE algorithm{};BCRYPT_HASH_HANDLE hash{};if(BCryptOpenAlgorithmProvider(&algorithm,BCRYPT_SHA256_ALGORITHM,nullptr,0)<0)throw std::runtime_error("SHA-256 unavailable");
 try{DWORD size=0,got=0;if(BCryptGetProperty(algorithm,BCRYPT_OBJECT_LENGTH,reinterpret_cast<BYTE*>(&size),sizeof(size),&got,0)<0)throw std::runtime_error("SHA-256 state unavailable");std::vector<BYTE> object(size);if(BCryptCreateHash(algorithm,&hash,object.data(),size,nullptr,0,0)<0)throw std::runtime_error("Cannot create SHA-256");std::ifstream in(file,std::ios::binary);if(!in)throw std::runtime_error("Cannot read downloaded file");std::array<char,65536> buffer{};while(in){in.read(buffer.data(),buffer.size());auto n=in.gcount();if(n&&BCryptHashData(hash,reinterpret_cast<BYTE*>(buffer.data()),static_cast<ULONG>(n),0)<0)throw std::runtime_error("SHA-256 failed");}if(!in.eof())throw std::runtime_error("File read failed");BYTE digest[32]{};if(BCryptFinishHash(hash,digest,32,0)<0)throw std::runtime_error("SHA-256 finalization failed");BCryptDestroyHash(hash);hash=nullptr;BCryptCloseAlgorithmProvider(algorithm,0);return hex(digest,32);}catch(...){if(hash)BCryptDestroyHash(hash);BCryptCloseAlgorithmProvider(algorithm,0);throw;}
}
bool trusted_installer(const std::filesystem::path &file,const std::string &pin){
 if(pin.size()!=64||!pe64(file))return false;
 WINTRUST_FILE_INFO info{};info.cbStruct=sizeof(info);info.pcwszFilePath=file.c_str();WINTRUST_DATA data{};data.cbStruct=sizeof(data);data.dwUIChoice=WTD_UI_NONE;data.fdwRevocationChecks=WTD_REVOKE_WHOLECHAIN;data.dwUnionChoice=WTD_CHOICE_FILE;data.pFile=&info;data.dwStateAction=WTD_STATEACTION_VERIFY;data.dwProvFlags=WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT;
 GUID action=WINTRUST_ACTION_GENERIC_VERIFY_V2;const LONG trust=WinVerifyTrust(nullptr,&action,&data);bool valid=false;
 if(trust==ERROR_SUCCESS){auto *provider=WTHelperProvDataFromStateData(data.hWVTStateData);auto *signer=provider?WTHelperGetProvSignerFromChain(provider,0,FALSE,0):nullptr;if(signer&&signer->csCertChain&&signer->pasCertChain[0].pCert){BYTE digest[32]{};DWORD n=sizeof(digest);if(CertGetCertificateContextProperty(signer->pasCertChain[0].pCert,CERT_SHA256_HASH_PROP_ID,digest,&n)&&n==32)valid=hex(digest,n)==pin;}}
 data.dwStateAction=WTD_STATEACTION_CLOSE;WinVerifyTrust(nullptr,&action,&data);return valid;
}
bool pe64_file(const std::filesystem::path& file){return pe64(file);}
}
