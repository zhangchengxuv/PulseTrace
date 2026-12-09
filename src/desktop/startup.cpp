#include "pulsetrace/desktop/startup.hpp"
#include "pulsetrace/protocol.hpp"
#include <cstdint>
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
std::uint64_t hkey_u64(HKEY root) { return reinterpret_cast<std::uintptr_t>(root); }
StartupTaskState parse_task(const Json &v) {
    return {v.value("available", false), v.value("registered", false), v.value("enabled", false)};
}
} // namespace

StartupRunState read_startup_run(HKEY root) {
    const auto v = call_util({{"op", "read_startup_run"}, {"root", hkey_u64(root)}});
    return {v.value("registered", false), v.value("blocked", false)};
}
void set_startup_run(bool enabled, const std::filesystem::path &exe,
                     const std::filesystem::path &data, HKEY root) {
    call_util({{"op", "set_startup_run"},
               {"enabled", enabled},
               {"exe", to_utf8(exe.wstring())},
               {"data", to_utf8(data.wstring())},
               {"root", hkey_u64(root)}});
}
bool calibrate_startup_run(const std::filesystem::path &exe, HKEY root) {
    return call_util({{"op", "calibrate_startup_run"},
                      {"exe", to_utf8(exe.wstring())},
                      {"root", hkey_u64(root)}})
        .get<bool>();
}
std::wstring startup_task_xml(const std::wstring &sid, const std::filesystem::path &exe,
                              const std::filesystem::path &data) {
    return to_wide(call_util({{"op", "startup_task_xml"},
                              {"sid", to_utf8(sid)},
                              {"exe", to_utf8(exe.wstring())},
                              {"data", to_utf8(data.wstring())}})
                       .get<std::string>());
}
StartupTaskState read_startup_task() noexcept {
    try {
        return parse_task(call_util({{"op", "read_startup_task"}}));
    } catch (...) {
        return {};
    }
}
StartupTaskState set_startup_mode(std::string_view mode, const std::filesystem::path &exe,
                                  const std::filesystem::path &data) {
    return parse_task(call_util({{"op", "set_startup_mode"},
                                 {"mode", std::string(mode)},
                                 {"exe", to_utf8(exe.wstring())},
                                 {"data", to_utf8(data.wstring())}}));
}
void remove_startup_task_for_installation(const std::wstring &sid,
                                          const std::filesystem::path &exe) {
    call_util({{"op", "remove_startup_task"},
               {"sid", to_utf8(sid)},
               {"exe", to_utf8(exe.wstring())}});
}
void lower_startup_task_for_installation(const std::wstring &sid,
                                         const std::filesystem::path &exe) {
    call_util({{"op", "lower_startup_task"},
               {"sid", to_utf8(sid)},
               {"exe", to_utf8(exe.wstring())}});
}
void write_startup_error(const char *stage, unsigned long error) noexcept {
    try {
        call_util({{"op", "write_startup_error"},
                   {"stage", stage ? stage : ""},
                   {"error", static_cast<std::uint64_t>(error)}});
    } catch (...) {
    }
}
} // namespace pulsetrace
