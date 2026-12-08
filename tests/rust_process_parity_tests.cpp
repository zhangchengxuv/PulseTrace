#include "pulsetrace/rust_json.hpp"
#include "reference/process_traffic.hpp"
#include <iostream>
#include <random>
#include <stdexcept>
using pulsetrace::Json;
int main(){
 std::size_t checks=0;
 try {
  pulsetrace_process_reference::ProcessTrafficCapture old;pulsetrace::rust::Model rust(18);
  const auto compare=[&](const char* op,Json p=Json::object()){
   p["operation"]=op;const auto expected=old.replay(p),actual=rust.call(op,p);++checks;
   if(expected!=actual)throw std::runtime_error(std::string(op)+" process parity at "+std::to_string(checks));return actual;
  };
  const auto payload=[](std::uint32_t pid,std::uint32_t size){std::vector<std::uint8_t> bytes(8);for(unsigned i=0;i<4;++i){bytes[i]=pid>>(i*8);bytes[4+i]=size>>(i*8);}return bytes;};
  const std::int64_t epoch=116444736000000000LL;
  std::mt19937_64 random(0x70726f63657373);
  for(unsigned i=0;i<25000;++i){
   const auto id=std::array<unsigned,8>{10,11,26,27,42,43,58,59}[i%8];const auto time=epoch+1000LL*600000000+i*100;
   Json p={{"bytes",payload(random()%100,static_cast<std::uint32_t>(random()))},{"id",id},{"time",time}};
   switch(i%19){
    case 0:p["gate"]=false;break;case 1:p["accepting"]=false;break;case 2:p["provider"]=false;break;
    case 3:p["gate_start"]=time+1;break;case 4:p["id"]=1001;break;case 5:p["version"]=1;break;
    case 6:p["schema"]=false;break;case 7:p["bytes"]=Json::array();break;
    case 8:p["time"]=epoch-1;break;case 9:p["gate_start"]=time;break;
    case 10:p["bytes"]=payload(17,0);break;
   }
   compare("event",p);if(i%223==0)compare("drain");
  }
  compare("drain");
  for(unsigned i=0;i<33000;++i)compare("event",{{"bytes",payload(i,100)},{"time",epoch+1000LL*600000000}});
  // Existing buckets still accumulate after capacity; no partial queue flush.
  compare("event",{{"bytes",payload(1,55)},{"time",epoch+1000LL*600000000+7}});
  const auto full=compare("drain");
  if(full["rows"].size()!=32768||full["overflow"]!=232||full["rows"][1]["bytes"]!=155)throw std::runtime_error("Native queue capacity contract");
  ++checks;compare("drain");
  std::cout<<checks<<" synthetic process-traffic gate, event, bucket and capacity checks passed\n";return 0;
 }catch(const std::exception& error){std::cerr<<error.what()<<'\n';return 1;}
}
