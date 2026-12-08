#include "pulsetrace/network_selection.hpp"
#include "reference/network_monitor.hpp"
#include "reference/network_selection.hpp"
#include "reference/network_fixture.hpp"
#include <iostream>
#include <random>
using namespace pulsetrace;
namespace old=pulsetrace_network_reference;
namespace {std::uint64_t checks{};void same(const Json& a,const Json& b,const char* what){++checks;if(a!=b)throw std::runtime_error(std::string(what)+"\nRust: "+a.dump()+"\nC++: "+b.dump());}}
int main(){try{
 rust::Model current(15);old::NetworkMonitor reference;
 std::mt19937_64 rng(0x50756c73654e6574ULL);std::uint64_t tick=1000;std::int64_t minute=29000000;
 for(unsigned i=0;i<1500;++i){if(i%137==0)minute+=500;else if(i%10==0)++minute;tick+=i%31==0?0:i%41==0?std::uint64_t(-500):997;
  Json faces=Json::array();for(unsigned j=0;j<6;++j){if((rng()%7)==0)continue;const auto type=std::array<unsigned,6>{6,71,23,131,24,53}[j];const auto counter=i%43==0?0:static_cast<std::uint64_t>(i)*1000+j*7;
   faces.push_back({{"id",std::to_string(10+j)},{"luid",10+j},{"index",j+1},{"name","Synthetic 网卡 "+std::to_string(j)},{"description","Synthetic adapter"},{"type",type},{"up",rng()%5!=0},{"physical",j<2||i%19==0},{"ipv4_configured",rng()%2!=0},{"ipv6_configured",rng()%2!=0},{"default_cost",i%11==0?std::numeric_limits<std::uint64_t>::max():j%2?20u:10u},{"in_octets",counter},{"out_octets",counter*3},{"mac",j%2?Json::array({0,1,2,3,4,5}):Json::array({0,1,2,3,4,5,6,7})}});
  }
  const auto selected=i%4==0?std::to_string(10+i%8):std::string();const auto observed=1700000000000LL+static_cast<std::int64_t>(i)*1000;
  old::fixture::observed={{"interfaces",faces},{"tick",tick},{"observed_ms",observed}};
  auto input=old::fixture::observed;input["minute"]=minute;input["enabled"]=i%9!=0;input["selected"]=selected;input["ipv4_internet"]=nullptr;input["ipv6_internet"]=nullptr;
  Json visible=Json::array();for(const auto& r:faces)if(r["type"]!=24)visible.push_back(r);input["interfaces"]=visible;
  auto actual=current.call("consume",input);const auto expected=reference.sample(minute,i%9!=0,selected);
  Json capture=actual["capture"];capture.erase("physical");same(capture,old::NdisCapture::last,"capture selection and gate");
  actual=current.call("finish",{{"sample",actual},{"protocol_capture",{{"available",actual["capture"]["enabled"]},{"fixture",true}}}});
  same(actual["status"],expected.status,"network status parity");same(actual["rows"],expected.rows,"interface byte/link counters parity");same(actual["events"],expected.events,"interface event ordering parity");
  if(i%89==0){current.call("reset");reference.reset_baseline();}
 }
 for(unsigned i=0;i<3000;++i){std::vector<NetworkCandidate> candidates;std::vector<old::NetworkCandidate> previous;for(unsigned j=0;j<i%13;++j){const auto id=std::to_string(j);const bool up=rng()%2,physical=rng()%2;const auto cost=rng()%3==0?std::numeric_limits<std::uint64_t>::max():rng()%100;candidates.push_back({id,up,physical,cost});previous.push_back({id,up,physical,cost});}const std::string selected=i%7==0?"synthetic-explicit":"";const auto last=std::to_string(i%13);same(select_network_interface(candidates,selected,last),old::select_network_interface(previous,selected,last),"default route/cost/tie selection parity");}
 std::cout<<checks<<" Rust/C++ network observation checks passed\n";return 0;
 }catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
