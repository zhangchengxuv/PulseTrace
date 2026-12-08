struct Endpoint {std::wstring host;std::uint16_t port{};bool tls{};};
Endpoint endpoint(const std::string &url){
 if(url.size()>128)throw std::invalid_argument("Controller must be a loopback HTTP(S) origin with an explicit port");
 Endpoint e;std::string rest;if(url.starts_with("http://")){rest=url.substr(7);}else if(url.starts_with("https://")){rest=url.substr(8);e.tls=true;}else throw std::invalid_argument("Controller requires HTTP or HTTPS");
 const auto colon=rest.rfind(':');if(colon==std::string::npos)throw std::invalid_argument("Controller requires an explicit port");
 const auto host=rest.substr(0,colon),port=rest.substr(colon+1);
 if(host!="127.0.0.1"&&host!="[::1]"&&host!="localhost")throw std::invalid_argument("Only explicit loopback controllers are supported");
 if(port.empty()||port.size()>5||port.find_first_not_of("0123456789")!=std::string::npos)throw std::invalid_argument("Invalid controller port");
 const auto p=std::stoul(port);if(!p||p>65535)throw std::invalid_argument("Invalid controller port");e.port=static_cast<std::uint16_t>(p);e.host=host=="[::1]"?L"::1":L"127.0.0.1";return e;
}
