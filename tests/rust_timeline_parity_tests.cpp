#include "pulsetrace/music.hpp"
#include "pulsetrace/app_usage.hpp"
#include "reference/music.hpp"
#include "reference/app_usage.hpp"
#include <iostream>
#include <stdexcept>
namespace pt=pulsetrace;
namespace old=pulsetrace_reference;
namespace {
std::uint64_t checks{},seed=0x7319acd252712bd3ULL;
std::uint64_t next(){seed^=seed<<13;seed^=seed>>7;seed^=seed<<17;return seed;}
void check(bool ok,const char* message){++checks;if(!ok)throw std::runtime_error(message);}
old::MusicObservation legacy(const pt::MusicObservation& s){return {s.session,s.player,s.title,s.artist,s.album,s.track,s.position_ms,s.duration_ms,s.playing};}
void music(){
 pt::MusicTimeline current;old::MusicTimeline reference;
 const std::vector<std::string> titles{"Song","  SONG\t", "ＡＢＣ　１２３", "\xC3\x89\xCE\xA3", "音乐 🎵"};
 for(const auto& title:titles){pt::MusicObservation s{"session","qq",title," Artist ","ＡＬＢＵＭ",1,0,180000,true};check(pt::music_identity(s)==old::music_identity(legacy(s)),"Windows music normalization parity");}
 for(const std::string player:{"QQMusic.exe","tencent.qqmusic_123","TencentTechnology(Shenzhen)Co.Ltd.QQMusic_abc","CLOUDMUSIC.EXE","netease.cloudmusic_app","Other.exe"})check(pt::music_player(player)==old::music_player(player),"player identity parity");
 std::uint64_t tick=1000;std::int64_t utc=60000,position=0;
 for(unsigned i=0;i<12000;++i){
  const auto n=next();auto delta=static_cast<std::int64_t>(n%8000);
  tick+=delta;utc+=delta;position+=delta;
  if(i%29==0)utc-=2000;if(i%71==0)tick-=500;if(i%97==0)position=0;
  std::vector<pt::MusicObservation> values{{"primary","qq",titles[(i/53)%titles.size()],"Artist","Album",1,position,180000,i%7!=0},
   {"secondary","netease","Other","","",2,-1,-1,i%3!=0}};
  if(i%19==0)values.push_back(values.front());if(i%37==0)values.erase(values.begin());if(i%109==0)values.clear();
  std::vector<old::MusicObservation> original;for(const auto& s:values)original.push_back(legacy(s));
  const auto threshold=static_cast<unsigned>(n%61);
  current.observe(values,tick,utc,threshold);reference.observe(original,tick,utc,threshold);
  if(i%131==0){check(current.rows()==reference.rows(),"music minute rows parity");current.persisted_before(utc/60000-10);reference.persisted_before(utc/60000-10);}
  if(i%503==0){current.reset();reference.reset();}
  if(i%2003==0){current.clear();reference.clear();}
 }
 check(current.rows()==reference.rows(),"final music rows parity");
 auto copied=current;auto old_copy=reference;copied.clear();old_copy.clear();check(copied.rows()==old_copy.rows()&&current.rows()==reference.rows(),"music clone isolation");
}
void usage(){
 pt::UsageTimeline current;old::UsageTimeline reference;
 pt::UsageObservation s{1000,1000,59000,"app","App","C:\\fixture.exe",true};
 for(unsigned i=0;i<25000;++i){
  const auto n=next();const auto delta=n%3000;
  s.tick+=delta;s.utc_ms+=static_cast<std::int64_t>(delta);s.identity="app"+std::to_string((n>>16)%7);s.valid=i%17!=0;
  if(i%31==0)s.last_input=s.tick-(n%500);if(i%37==0)s.utc_ms-=2000;if(i%107==0)s.tick-=500;
  if(i%113==0)s.utc_ms+=3000;if(i%199==0)s.identity.clear();
  const auto idle=static_cast<unsigned>(n%121);
  current.observe(s,idle);reference.observe({s.tick,s.last_input,s.utc_ms,s.identity,s.name,s.path,s.valid},idle);
  check(current.gaps()==reference.gaps(),"usage gap diagnostics parity");
  if(i%197==0){check(current.rows()==reference.rows(),"usage minute rows parity");current.persisted_before(s.utc_ms/60000-7);reference.persisted_before(s.utc_ms/60000-7);}
  if(i%503==0){current.reset();reference.reset();}
  if(i%2003==0){current.clear();reference.clear();}
 }
 check(current.rows()==reference.rows(),"final usage rows parity");
 auto copied=current;auto old_copy=reference;copied.clear();old_copy.clear();check(copied.rows()==old_copy.rows()&&current.rows()==reference.rows(),"usage clone isolation");
}
}
int main(){try{music();usage();std::cout<<checks<<" timeline parity checks passed (37000 synthetic observations)\n";return 0;}catch(const std::exception& e){std::cerr<<e.what()<<'\n';return 1;}}
