#include "pulsetrace/protocol.hpp"
#include <windows.h>
#include <cstdint>
#include <filesystem>
#include <stdexcept>
#include <string>

namespace pulsetrace {
namespace {
extern "C" void pt_desktop_util(const std::uint8_t *, std::size_t,
                                void (*)(bool, const std::uint8_t *, std::size_t, void *), void *);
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
std::wstring to_wide(const std::string &s) {
    if (s.empty())
        return {};
    int len = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
    std::wstring out(static_cast<std::size_t>(len), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), out.data(), len);
    return out;
}
Json call_util(const Json &req) {
    const auto text = req.dump();
    Reply reply;
    pt_desktop_util(reinterpret_cast<const std::uint8_t *>(text.data()), text.size(), receive,
                    &reply);
    if (!reply.ok)
        throw std::runtime_error(reply.payload);
    return reply.payload.empty() ? Json() : Json::parse(reply.payload);
}
} // namespace

void check_install_path(const std::filesystem::path &directory) {
    call_util({{"op", "check_install_path"}, {"path", to_utf8(directory.wstring())}});
}
std::wstring current_user_sid() {
    return to_wide(call_util({{"op", "current_user_sid"}}).get<std::string>());
}
void set_install_permissions(const std::filesystem::path &app, const std::wstring &sid,
                             bool unlock) {
    call_util({{"op", "set_install_permissions"},
               {"app", to_utf8(app.wstring())},
               {"sid", to_utf8(sid)},
               {"unlock", unlock}});
}
} // namespace pulsetrace
