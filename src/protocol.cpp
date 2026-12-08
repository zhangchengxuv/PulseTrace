#include "pulsetrace/protocol.hpp"
#include "pulsetrace/rust_json.hpp"
#include <stdexcept>
namespace pulsetrace {
Json parse_message(const std::string& text,Json* request_id){
 if(request_id)*request_id=nullptr;
 const auto result=rust::Model(6).call("parse",{{"text",text}});
 if(request_id)*request_id=result.at("request_id");
 if(!result.at("error").is_null())throw std::invalid_argument(result.at("error").get<std::string>());
 return result.at("request");
}
void validate_request(const Json& request){rust::Model(6).call("validate",request);}
std::wstring quote_windows_argument(const std::wstring &argument) {
    static_assert(sizeof(wchar_t)==sizeof(std::uint16_t));
    std::wstring result(argument.size()*2+2,L'\0');
    result.resize(rust::pt_quote_windows_argument(reinterpret_cast<const std::uint16_t*>(argument.data()),
        argument.size(),reinterpret_cast<std::uint16_t*>(result.data()),result.size()));
    return result;
}
}
