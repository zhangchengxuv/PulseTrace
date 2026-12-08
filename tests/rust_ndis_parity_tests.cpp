#include "pulsetrace/rust_json.hpp"
#include "reference/ndis_capture.hpp"
#include <algorithm>
#include <iostream>
#include <random>
#include <stdexcept>
using pulsetrace::Json;
int main() {
    std::size_t checks=0;
    try {
        pulsetrace::rust::Model rust(16);
        pulsetrace_ndis_reference::NdisCapture old;
        const auto compare=[&](const char* op,const Json& p=Json::object()) {
            const auto expected=old.replay(op,p),actual=rust.call(op,p);++checks;
            if(expected!=actual)throw std::runtime_error(std::string(op)+" parity at "+std::to_string(checks)+"\nexpected "+expected.dump()+"\nactual "+actual.dump());
            return actual;
        };
        for(const auto* name:{"","Other.12.1","PulseTrace.Ndis.","PulseTrace.Ndis.0.1","PulseTrace.Ndis.1.","PulseTrace.Ndis..1","PulseTrace.Ndis.1.2.3","PulseTrace.Ndis.-1.2","PulseTrace.Ndis.4294967295.1","PulseTrace.Ndis.4294967296.1","PulseTrace.Ndis.001.0002","PulseTrace.Ndis.1.2x"})compare("owner",{{"name",name}});
        std::mt19937_64 random(0x6e646973);
        for(unsigned i=0;i<1000;++i) {
            auto name="PulseTrace.Ndis."+std::to_string(random())+"."+std::to_string(random());
            if(i%3==0)name="PulseTrace.Ndis."+std::to_string(static_cast<std::uint32_t>(random()))+"."+std::to_string(random());
            compare("owner",{{"name",name}});
        }
        const std::array<std::uint8_t,6> mac{2,1,2,3,4,5};
        std::uint32_t index=7;std::uint64_t luid=42;
        compare("configure",{{"index",index},{"luid",luid},{"mac",mac}});
        compare("start_reset");
        const auto snapshot=[&](std::int64_t minute,std::uint64_t tick,bool running=true) {
            return compare("snapshot",{{"minute",minute},{"tick",tick},{"running",running},{"start_status",0},{"enable_status",0},{"process_status",0}});
        };
        snapshot(30000000,1000);
        // A known IPv4 upload validates the four-slot layout independently.
        std::vector<std::uint8_t> bytes(12+14+100);bytes[0]=7;bytes[8]=114;bytes[12]=4;
        std::copy(mac.begin(),mac.end(),bytes.begin()+18);bytes[24]=8;bytes[26]=0x45;bytes[29]=100;
        const std::int64_t epoch=116444736000000000LL;
        compare("event",{{"bytes",bytes},{"time",epoch+30000000LL*600000000},{"keyword",0x1c0000001ULL}});
        auto first=snapshot(30000000,2000);
        if(first["status"]["bytes"]!=Json::array({100,0,0,0})||first["status"]["rates"][0]!=100.0)throw std::runtime_error("Known IPv4 upload");
        ++checks;
        std::uint32_t lost=0,buffers_lost=0;
        for(unsigned i=0;i<12000;++i) {
            const std::int64_t minute=30000000+i/25;
            const std::int64_t time=epoch+minute*600000000+(i%25)*10000;
            const bool ipv6=random()%2,upload=random()%2;
            std::vector<std::uint8_t> frame(14+100);
            frame[0]=4;frame[6]=6;
            std::copy(mac.begin(),mac.end(),frame.begin()+(upload?6:0));
            if(ipv6){frame[12]=0x86;frame[13]=0xdd;frame[14]=0x60;frame[19]=60;frame[20]=6;}
            else{frame[12]=8;frame[14]=0x45;frame[17]=100;}
            std::uint64_t keyword=(upload?0x100000000ULL:0x200000000ULL)|0xc0000001ULL;
            unsigned version=0,id=1001,observed=index;bool provider=true;
            std::int64_t start=0,stop=0,cutoff=0;
            auto size=static_cast<unsigned>(frame.size());
            switch(i%29) {
                case 0:provider=false;break;
                case 1:id=1002;break;
                case 2:version=1;break;
                case 3:keyword&=~0x40000000ULL;break;
                case 4:keyword|=0x2000000;break;
                case 5:++size;break;
                case 6:keyword&=~1ULL;break;
                case 7:keyword^=0x300000000ULL;break;
                case 8:keyword|=0x300000000ULL;break;
                case 9:start=time+1;break;
                case 10:stop=time;break;
                case 11:cutoff=time;break;
                case 12:++observed;break;
                case 13:frame[12]=0x08;frame[13]=0x06;break;
                case 14:frame[0]=6;frame[6]=8;break;
                case 15:frame[14]=0x70;break;
                case 16:frame.resize(18);size=18;break;
                case 17:frame[19]=0;frame[20]=43;break;
                case 18:keyword=(keyword&~1ULL)|0x10000;break;
                case 19:start=time;stop=time+1;cutoff=time+1;break;
            }
            std::vector<std::uint8_t> raw(12);for(unsigned j=0;j<4;++j){raw[j]=static_cast<std::uint8_t>(observed>>(j*8));raw[8+j]=static_cast<std::uint8_t>(size>>(j*8));}
            raw.insert(raw.end(),frame.begin(),frame.end());if(i%131==0)raw.resize(i%12);
            compare("event",{{"bytes",raw},{"time",time},{"keyword",keyword},{"version",version},{"id",id},{"provider",provider},{"start",start},{"stop",stop},{"cutoff",cutoff}});
            if(i%61==0){lost+=random()%3;buffers_lost+=random()%2;compare("meta",{{"lost",lost},{"buffers_lost",buffers_lost},{"error",i%122==0?"ETW quality query failed: 5":""}});}
            if(i%17==0)snapshot(minute,3000+i*80,i%119!=0);
            if(i%197==0) {
                compare("archive");luid=42+(i/197)%3;index=7+(i/197)%3;
                compare("configure",{{"index",index},{"luid",luid},{"mac",mac}});compare("start_reset");lost=buffers_lost=0;
            }
        }
        snapshot(30000479,10000000);
        compare("archive");snapshot(30000600,10000001,false);
        std::cout<<checks<<" synthetic NDIS event, gate, archive, loss, rate and owner checks passed\n";
        return 0;
    } catch(const std::exception& error) {std::cerr<<error.what()<<'\n';return 1;}
}
