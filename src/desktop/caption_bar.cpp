#include "pulsetrace/desktop/caption_bar.hpp"
#include "pulsetrace/protocol.hpp"
#include <cstdint>
#include <string>

namespace pulsetrace {
namespace {
extern "C" {
void *pt_caption_new() noexcept;
void pt_caption_delete(void *) noexcept;
bool pt_caption_message(void *, std::uint32_t, std::uintptr_t, std::intptr_t,
                        std::intptr_t *) noexcept;
void pt_caption_call(void *, const std::uint8_t *, std::size_t,
                     void (*)(bool, const std::uint8_t *, std::size_t, void *), void *);
}
struct Reply {
    bool ok{};
    std::string payload;
};
void receive(bool ok, const std::uint8_t *b, std::size_t n, void *ctx) noexcept {
    auto &r = *static_cast<Reply *>(ctx);
    r.ok = ok;
    if (b && n)
        r.payload.assign(reinterpret_cast<const char *>(b), n);
}
std::string to_utf8(const std::wstring &w) {
    if (w.empty())
        return {};
    int len = WideCharToMultiByte(CP_UTF8, 0, w.data(), static_cast<int>(w.size()), nullptr, 0,
                                  nullptr, nullptr);
    std::string out(static_cast<std::size_t>(len), '\0');
    WideCharToMultiByte(CP_UTF8, 0, w.data(), static_cast<int>(w.size()), out.data(), len, nullptr,
                        nullptr);
    return out;
}
Json call_bar(void *handle, const Json &req) {
    const auto text = req.dump();
    Reply reply;
    pt_caption_call(handle, reinterpret_cast<const std::uint8_t *>(text.data()), text.size(),
                    receive, &reply);
    return reply.ok && !reply.payload.empty() ? Json::parse(reply.payload) : Json();
}
} // namespace

CaptionBar::CaptionBar() : handle_(pt_caption_new()) { sync(); }
CaptionBar::~CaptionBar() {
    if (handle_) {
        pt_caption_delete(handle_);
        handle_ = nullptr;
    }
}
void CaptionBar::sync() const {
    const auto st = call_bar(handle_, {{"op", "state"}});
    if (!st.is_object())
        return;
    dark_ = st.value("dark", true);
    active_ = st.value("active", true);
    transparent_ = st.value("transparency", true);
    reduced_motion_ = st.value("reduced_motion", false);
    bg_ = static_cast<COLORREF>(st.value("background", 0u));
    fg_ = static_cast<COLORREF>(st.value("foreground", 0u));
    capture_diagnostic_ = st.value("diagnostic", std::string());
}
int CaptionBar::height() const { return 0; }
void CaptionBar::layout() {}
void CaptionBar::paint(HDC) {}
void CaptionBar::create(HWND window, HINSTANCE) {
    call_bar(handle_, {{"op", "create"}, {"window", reinterpret_cast<std::uintptr_t>(window)}});
    sync();
}
void CaptionBar::theme(const std::string &setting) {
    call_bar(handle_, {{"op", "theme"}, {"setting", setting}});
    sync();
}
bool CaptionBar::message(UINT m, WPARAM w, LPARAM l, LRESULT &result) {
    std::intptr_t out = 0;
    const bool handled = pt_caption_message(handle_, m, w, l, &out);
    if (m == WM_ACTIVATE || m == WM_SETTINGCHANGE || m == WM_THEMECHANGED || m == WM_DPICHANGED)
        sync();
    if (handled)
        result = static_cast<LRESULT>(out);
    return handled;
}
POINT CaptionBar::caption_point() const {
    const auto pt = call_bar(handle_, {{"op", "caption_point"}});
    return pt.is_array() && pt.size() == 2 ? POINT{pt[0].get<LONG>(), pt[1].get<LONG>()} : POINT{};
}
POINT CaptionBar::maximize_point() const {
    const auto pt = call_bar(handle_, {{"op", "maximize_point"}});
    return pt.is_array() && pt.size() == 2 ? POINT{pt[0].get<LONG>(), pt[1].get<LONG>()} : POINT{};
}
bool CaptionBar::consume_changed() {
    return call_bar(handle_, {{"op", "consume_changed"}}).get<bool>();
}
bool CaptionBar::transparency() const { return transparent_; }
bool CaptionBar::reduced_motion() const { return reduced_motion_; }
bool CaptionBar::active() const { return active_; }
bool CaptionBar::dark() const { return dark_; }
const std::string &CaptionBar::capture_diagnostic() const { return capture_diagnostic_; }
COLORREF CaptionBar::background() const { return bg_; }
COLORREF CaptionBar::foreground() const { return fg_; }
bool CaptionBar::capture_frame(const std::filesystem::path &page,
                               const std::filesystem::path &output) {
    return call_bar(handle_, {{"op", "capture_frame"},
                              {"page", to_utf8(page.wstring())},
                              {"output", to_utf8(output.wstring())}})
        .get<bool>();
}
} // namespace pulsetrace
