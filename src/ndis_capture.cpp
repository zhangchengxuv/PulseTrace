#include "pulsetrace/ndis_capture.hpp"
#include "pulsetrace/rust_json.hpp"
namespace pulsetrace {
namespace {
extern "C" std::int64_t pt_capture_clock() noexcept;
extern "C" void pt_ndis_set_window(void*,const void*) noexcept;
}
std::int64_t capture_clock() noexcept {return pt_capture_clock();}
struct NdisCapture::Impl {
    rust::Model model{17};
    explicit Impl(CaptureWindow* window) {pt_ndis_set_window(model.native_handle(),window?window->native_handle():nullptr);}
};
NdisCapture::NdisCapture(CaptureWindow* window):p_(std::make_unique<Impl>(window)){}
NdisCapture::~NdisCapture()=default;
void NdisCapture::configure(bool enabled,unsigned index,std::uint64_t luid,const std::array<std::uint8_t,6>& mac) {
    p_->model.call("configure",{{"enabled",enabled},{"index",index},{"luid",luid},{"mac",mac}});
}
Json NdisCapture::snapshot(std::int64_t minute,Json& rows) {
    auto result=p_->model.call("snapshot",{{"minute",minute}});
    for(auto& row:result["rows"])rows.push_back(std::move(row));
    return std::move(result["status"]);
}
} // namespace pulsetrace
