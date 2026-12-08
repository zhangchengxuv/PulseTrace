#include "app_usage.hpp"
#include <chrono>
#include <windows.h>
#include <wtsapi32.h>
#include <algorithm>
#include <atomic>
#include <filesystem>
#include <mutex>
#include <thread>
namespace pulsetrace_reference {
void UsageTimeline::observe(const UsageObservation &s,unsigned idle_seconds){
    if(!has_previous_){anchor_tick_=s.tick;anchor_utc_=s.utc_ms;}
    if(has_previous_&&s.tick>previous_.tick){
        const auto elapsed=s.tick-previous_.tick;
        const auto wall=s.utc_ms-previous_.utc_ms;
        const auto mapped_now=anchor_utc_+static_cast<std::int64_t>(s.tick-anchor_tick_);
        if(elapsed>2500||std::abs(wall-static_cast<std::int64_t>(elapsed))>1500||std::abs(s.utc_ms-mapped_now)>1500){
            ++gaps_;anchor_tick_=s.tick;anchor_utc_=s.utc_ms;
        }
        else if(previous_.valid&&!previous_.identity.empty()){
            const auto a=previous_.tick,b=s.tick,threshold=static_cast<std::uint64_t>(idle_seconds)*1000;
            // Union of the previously known activity interval and a newly observed input.
            const auto old_end=std::clamp(previous_.last_input+threshold,a,b);
            const bool new_input=s.last_input>previous_.last_input&&s.last_input<=b;
            const auto new_begin=new_input?std::clamp(s.last_input,a,b):b;
            const auto new_end=new_input?std::clamp(s.last_input+threshold,new_begin,b):b;
            for(auto begin=a;begin<b;){
                // Map one monotonic segment with one UTC anchor. Re-anchoring at every
                // sample creates overlapping minute fragments under ordinary tick jitter.
                const auto utc=anchor_utc_+static_cast<std::int64_t>(begin-anchor_tick_);
                if(utc<0){++gaps_;break;}
                if(utc<last_credited_utc_){++gaps_;begin+=std::min(b-begin,static_cast<std::uint64_t>(last_credited_utc_-utc));continue;}
                const auto end=std::min(b,begin+static_cast<std::uint64_t>(60000-utc%60000));
                const auto overlap=[](auto x,auto y,auto lo,auto hi){return std::min(y,hi)>std::max(x,lo)?std::min(y,hi)-std::max(x,lo):0ULL;};
                auto active=s.last_input<previous_.last_input?0ULL:overlap(begin,end,a,old_end)+overlap(begin,end,new_begin,new_end)-overlap(begin,end,new_begin,std::min(old_end,new_end));
                auto key=std::make_pair(utc/60000,previous_.identity);
                if(!buckets_.contains(key)&&buckets_.size()>=20000){++gaps_;break;}
                auto &r=buckets_[key];if(r.is_null())r={{"minute",key.first},{"key",key.second},{"name",previous_.name},{"path",previous_.path},{"foreground_ms",0ULL},{"active_ms",0ULL}};
                r["foreground_ms"]=r["foreground_ms"].get<std::uint64_t>()+end-begin;
                r["active_ms"]=r["active_ms"].get<std::uint64_t>()+std::min(active,end-begin);
                last_credited_utc_=utc+static_cast<std::int64_t>(end-begin);begin=end;
            }
        }
    }
    previous_=s;has_previous_=true;
}
Json UsageTimeline::rows()const{Json result=Json::array();for(const auto &[k,r]:buckets_)result.push_back(r);return result;}
void UsageTimeline::persisted_before(std::int64_t minute){for(auto it=buckets_.begin();it!=buckets_.end()&&it->first.first<minute;)it=buckets_.erase(it);}
}
