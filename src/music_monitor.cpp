#include "pulsetrace/music.hpp"
namespace pulsetrace {
struct MusicMonitor::Impl { rust::Model model{22}; };
MusicMonitor::MusicMonitor():impl_(std::make_unique<Impl>()){}
MusicMonitor::~MusicMonitor(){stop();}
void MusicMonitor::configure(const Json& config,bool monitoring){impl_->model.call("configure",{{"config",config},{"monitoring",monitoring}});}
void MusicMonitor::invalidate()noexcept{try{impl_->model.call("invalidate");}catch(...) {}}
void MusicMonitor::stop(){impl_->model.call("stop");}
void MusicMonitor::clear(){impl_->model.call("clear");}
Json MusicMonitor::rows()const{return impl_->model.call("rows");}
Json MusicMonitor::status()const{return impl_->model.call("status");}
void MusicMonitor::persisted_before(std::int64_t minute){impl_->model.call("persisted_before",{{"minute",minute}});}
}
