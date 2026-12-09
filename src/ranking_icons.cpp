#include "pulsetrace/traffic_rankings.hpp"
namespace pulsetrace {
std::string application_icon(const std::string& path){return rust::Model(4).call("icon",{{"path",path}}).get<std::string>();}
}
