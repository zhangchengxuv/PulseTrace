#include "pulsetrace/raw_input_host.hpp"
#include <cstddef>
#include <exception>
#include <stdexcept>
namespace pulsetrace {
namespace {
extern "C" {
using RawReply=void(*)(bool,const std::uint8_t*,std::size_t,void*);
void* pt_raw_host_new(void*,std::uint32_t,bool,bool,void*,bool(*)(void*),void(*)(void*,unsigned,std::uint64_t,std::uint64_t,std::uint64_t),void(*)(void*,std::uintptr_t,std::uint16_t,std::uint16_t,std::uint16_t,std::int64_t),RawReply,void*);
void pt_raw_host_delete(void*);
void pt_raw_host_run(const void*,RawReply,void*);
void pt_raw_host_metrics(const void*,ProbeMetrics*)noexcept;
std::int64_t pt_input_utc_now_ms()noexcept;
}
struct Reply{bool ok{};std::string error;std::exception_ptr failure;};
void receive(bool ok,const std::uint8_t* bytes,std::size_t size,void* context)noexcept{
 auto& out=*static_cast<Reply*>(context);try{out.ok=ok;if(size)out.error.assign(reinterpret_cast<const char*>(bytes),size);else out.error.clear();}catch(...){out.failure=std::current_exception();}
}
static_assert(sizeof(ProbeMetrics)==352&&alignof(ProbeMetrics)==8);
static_assert(offsetof(ProbeMetrics,mouse_packets)==16&&offsetof(ProbeMetrics,callback_histogram)==80&&offsetof(ProbeMetrics,queue_delay_histogram)==176);
static_assert(offsetof(ProbeMetrics,private_start)==264&&offsetof(ProbeMetrics,elapsed_seconds)==304&&offsetof(ProbeMetrics,start_utc_ms)==336);
}
struct RawInputHost::Impl {
 RawInputHost& owner;void* handle{};
 explicit Impl(RawInputHost& owner):owner(owner){
  Reply reply;handle=pt_raw_host_new(owner.mouse_.native_handle(),owner.options_.seconds,owner.options_.keyboard_count,owner.options_.callbacks!=nullptr,&owner,enabled,notify,keyboard,receive,&reply);
  if(reply.failure){if(handle)pt_raw_host_delete(handle);std::rethrow_exception(reply.failure);}
  if(!handle){if(reply.error=="seconds must be 1..604800")throw std::invalid_argument(reply.error);throw std::runtime_error(reply.error);}
 }
 ~Impl(){pt_raw_host_delete(handle);}
 static bool enabled(void* context)noexcept{const auto& self=*static_cast<RawInputHost*>(context);return !self.options_.callbacks||self.options_.callbacks->capture_enabled();}
 static void keyboard(void* context,std::uintptr_t device,std::uint16_t scan,std::uint16_t flags,std::uint16_t vk,std::int64_t minute)noexcept{const auto& self=*static_cast<RawInputHost*>(context);if(self.options_.callbacks)self.options_.callbacks->on_keyboard(device,scan,flags,vk,minute);}
 static void notify(void* context,unsigned event,std::uint64_t a,std::uint64_t b,std::uint64_t c)noexcept{
  const auto& self=*static_cast<RawInputHost*>(context);auto* callback=self.options_.callbacks;if(!callback)return;
  switch(event){
   case 0:callback->on_ready(reinterpret_cast<HWND>(a));break;
   case 1:callback->on_tick(self.mouse_);break;
   case 2:callback->on_reset();break;
   case 3:callback->on_device_removed(a);break;
   case 4:callback->on_session_locked(a!=0);break;
   case 5:callback->on_power_suspended(a!=0);break;
   case 6:callback->on_registration_error(static_cast<unsigned long>(a));break;
   case 7:callback->on_session_status(a!=0,static_cast<unsigned long>(b));break;
   case 8:callback->on_flush_requested();break;
   case 9:callback->on_input_metrics(a,b,c);break;
   default:break;
  }
 }
};
std::int64_t utc_now_ms()noexcept{return pt_input_utc_now_ms();}
RawInputHost::RawInputHost(ProbeOptions options):options_(options),mouse_(options.retained_minutes),impl_(std::make_unique<Impl>(*this)){}
RawInputHost::~RawInputHost()=default;
void RawInputHost::run(){Reply reply;pt_raw_host_run(impl_->handle,receive,&reply);if(reply.failure)std::rethrow_exception(reply.failure);if(!reply.ok){if(reply.error=="RawInputHost is single-use")throw std::logic_error(reply.error);throw std::runtime_error(reply.error);}}
const ProbeMetrics& RawInputHost::metrics()const noexcept{pt_raw_host_metrics(impl_->handle,&metrics_);return metrics_;}
}
