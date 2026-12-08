#include "pulsetrace/music.hpp"
namespace pulsetrace {
namespace {
Json song_json(const MusicObservation& s){
 return {{"session",s.session},{"player",s.player},{"title",s.title},{"artist",s.artist},{"album",s.album},
  {"track",s.track},{"position_ms",s.position_ms},{"duration_ms",s.duration_ms},{"playing",s.playing}};
}
}
std::string music_player(std::string source){return rust::Model(2).call("player",{{"source",source}}).get<std::string>();}
std::string music_identity(const MusicObservation& song){return rust::Model(2).call("identity",song_json(song)).get<std::string>();}
void MusicTimeline::observe(const std::vector<MusicObservation>& values,std::uint64_t tick,std::int64_t utc,unsigned threshold){
 Json rows=Json::array();for(const auto& song:values)rows.push_back(song_json(song));
 model_.call("observe",{{"values",rows},{"tick",tick},{"utc_ms",utc},{"threshold",threshold}});
}
void MusicTimeline::reset(){model_.call("reset");}
void MusicTimeline::clear(){model_.call("clear");}
Json MusicTimeline::rows()const{return model_.call("rows");}
void MusicTimeline::persisted_before(std::int64_t minute){model_.call("persisted_before",{{"minute",minute}});}
}
