#include "pulsetrace/pending_store.hpp"
#include "pulsetrace/rust_json.hpp"
namespace pulsetrace {
namespace {
std::string path_utf8(const std::filesystem::path& path){const auto s=path.u8string();return {s.begin(),s.end()};}
Json pending_call(const std::filesystem::path& directory,const char* operation,Json params=Json::object()){
 params["directory"]=path_utf8(directory);return rust::Model(7).call(operation,std::move(params));
}
}
void PendingStore::stage(const Json& batch)const{pending_call(directory_,"stage",{{"batch",batch}});}
std::vector<std::filesystem::path> PendingStore::files()const{
 std::vector<std::filesystem::path> files;for(const auto& row:pending_call(directory_,"files")){const auto s=row.get<std::string>();files.emplace_back(std::u8string(s.begin(),s.end()));}return files;
}
Json PendingStore::read(const std::filesystem::path& file)const{return pending_call(directory_,"read",{{"file",path_utf8(file)}});}
void PendingStore::acknowledge(const std::string& session)const{pending_call(directory_,"acknowledge",{{"session",session}});}
}
