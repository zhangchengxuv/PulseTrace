#include "pulsetrace/cloud_backup.hpp"
#include "pulsetrace/rust_bytes.hpp"
namespace pulsetrace {
CloudBytes cloud_encrypt(std::span<const unsigned char> bytes,const std::string& password){return rust::bytes_call({{"operation","encrypt"},{"password",password}},bytes);}
CloudBytes cloud_decrypt(std::span<const unsigned char> bytes,const std::string& password){return rust::bytes_call({{"operation","decrypt"},{"password",password}},bytes);}
std::string cloud_sha256(std::span<const unsigned char> bytes){const auto out=rust::bytes_call({{"operation","sha256"}},bytes);return {out.begin(),out.end()};}
}
