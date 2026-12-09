#include "pulsetrace/protocol.hpp"
#include "pulsetrace/version.hpp"
#include <windows.h>
#include <cstdint>
#include <iostream>
#include <string>
#include <vector>

namespace {
extern "C" void pt_desktop_maintenance(const std::uint8_t *, std::size_t,
                                       void (*)(bool, const std::uint8_t *, std::size_t, void *),
                                       void *);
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
std::string to_utf8(const wchar_t *w) {
    if (!w || !*w)
        return {};
    int len = WideCharToMultiByte(CP_UTF8, 0, w, -1, nullptr, 0, nullptr, nullptr);
    if (len <= 1)
        return {};
    std::string out(static_cast<std::size_t>(len - 1), '\0');
    WideCharToMultiByte(CP_UTF8, 0, w, -1, out.data(), len, nullptr, nullptr);
    return out;
}
} // namespace

int wmain(int argc, wchar_t **argv) {
    std::vector<std::string> args;
    args.reserve(static_cast<std::size_t>(argc));
    for (int i = 0; i < argc; ++i)
        args.push_back(to_utf8(argv[i]));
    const auto req =
        pulsetrace::Json{{"args", args}, {"version", std::string(pulsetrace::app_version)}}.dump();
    Reply reply;
    pt_desktop_maintenance(reinterpret_cast<const std::uint8_t *>(req.data()), req.size(), receive,
                           &reply);
    if (!reply.ok) {
        std::cerr << reply.payload << '\n';
        return 1;
    }
    const int code = reply.payload.empty() ? 0 : pulsetrace::Json::parse(reply.payload).get<int>();
    if (code == 2 && (argc < 2 || std::wstring(argv[1]) != L"--runtime-check")) {
        std::cerr << "PulseTraceMaintenance --close EXE | --backup SOURCE EMPTY_DEST | --import "
                     "PORTABLE_DATA EMPTY_DEST | --runtime-check\n";
    }
    return code;
}
