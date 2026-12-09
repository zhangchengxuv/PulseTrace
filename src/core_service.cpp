#include "pulsetrace/core_service.hpp"
#include "pulsetrace/version.hpp"
#include <cstddef>
#include <cstdint>
#include <exception>
#include <stdexcept>
#include <string>

namespace pulsetrace {
namespace {
extern "C" {
using CoreReply = void (*)(bool, const std::uint8_t *, std::size_t, void *);
using AsyncReplyInvoke = void (*)(void *, const std::uint8_t *, std::size_t);
using AsyncReplyDestroy = void (*)(void *);

void *pt_core_service_new(const std::uint16_t *, std::size_t, const std::uint8_t *, std::size_t,
                          CoreReply, void *);
void pt_core_service_delete(void *) noexcept;
void pt_core_service_call(const void *, const std::uint8_t *, std::size_t, CoreReply, void *);
void pt_core_service_request(const void *, bool, const std::uint8_t *, std::size_t, void *,
                             AsyncReplyInvoke, AsyncReplyDestroy, CoreReply, void *);
bool pt_core_service_capture_enabled(const void *) noexcept;
void pt_core_service_notify(const void *, std::uint32_t, std::uint64_t, std::uint64_t,
                            std::uint64_t) noexcept;
void pt_core_service_keyboard(const void *, std::uintptr_t, std::uint16_t, std::uint16_t,
                              std::uint16_t, std::int64_t) noexcept;
void pt_core_service_on_tick(const void *, const void *) noexcept;
}

struct SyncReply {
    bool ok{};
    std::string payload;
    std::exception_ptr failure;
};

void receive_sync(bool ok, const std::uint8_t *bytes, std::size_t len, void *context) noexcept {
    auto &out = *static_cast<SyncReply *>(context);
    try {
        out.ok = ok;
        if (bytes && len)
            out.payload.assign(reinterpret_cast<const char *>(bytes), len);
        else
            out.payload.clear();
    } catch (...) {
        out.failure = std::current_exception();
    }
}

void invoke_async(void *context, const std::uint8_t *bytes, std::size_t len) noexcept {
    auto *fn = static_cast<std::function<void(Json)> *>(context);
    try {
        if (fn && *fn) {
            auto parsed = Json::parse(bytes, bytes + len);
            (*fn)(std::move(parsed));
        }
    } catch (...) {
    }
    delete fn;
}

void destroy_async(void *context) noexcept {
    delete static_cast<std::function<void(Json)> *>(context);
}

Json call_core(const void *handle, const char *operation, const Json &params = Json::object()) {
    const auto request = Json{{"operation", operation}, {"params", params}}.dump();
    SyncReply reply;
    pt_core_service_call(handle, reinterpret_cast<const std::uint8_t *>(request.data()),
                         request.size(), receive_sync, &reply);
    if (reply.failure)
        std::rethrow_exception(reply.failure);
    if (!reply.ok) {
        if (reply.payload == "Core already started")
            throw std::logic_error(reply.payload);
        throw std::runtime_error(reply.payload);
    }
    return reply.payload.empty() ? Json() : Json::parse(reply.payload);
}

void submit_request(const void *handle, bool campus_snapshot, const Json &payload,
                    std::function<void(Json)> reply) {
    const auto bytes = payload.dump();
    auto *holder = new std::function<void(Json)>(std::move(reply));
    SyncReply sync;
    pt_core_service_request(handle, campus_snapshot,
                            reinterpret_cast<const std::uint8_t *>(bytes.data()), bytes.size(),
                            holder, invoke_async, destroy_async, receive_sync, &sync);
    if (sync.failure)
        std::rethrow_exception(sync.failure);
    if (!sync.ok)
        throw std::runtime_error(sync.payload);
}
} // namespace

CoreService::CoreService(std::filesystem::path data) {
    static_assert(sizeof(wchar_t) == sizeof(std::uint16_t));
    const auto normalized = std::filesystem::absolute(std::move(data)).lexically_normal();
    const auto wide = normalized.wstring();
    const std::string version(app_version);
    SyncReply reply;
    handle_ = pt_core_service_new(reinterpret_cast<const std::uint16_t *>(wide.data()),
                                  wide.size(),
                                  reinterpret_cast<const std::uint8_t *>(version.data()),
                                  version.size(), receive_sync, &reply);
    if (reply.failure) {
        if (handle_) {
            pt_core_service_delete(handle_);
            handle_ = nullptr;
        }
        std::rethrow_exception(reply.failure);
    }
    if (!handle_)
        throw std::runtime_error(reply.payload.empty() ? "Core service initialization failed"
                                                       : reply.payload);
}

CoreService::~CoreService() {
    if (handle_) {
        pt_core_service_delete(handle_);
        handle_ = nullptr;
    }
}

void CoreService::start() { call_core(handle_, "start"); }
void CoreService::stop() { call_core(handle_, "stop"); }
Json CoreService::status() const { return call_core(handle_, "status"); }
Json CoreService::zen_sample() const { return call_core(handle_, "zen_sample"); }
Json CoreService::campus_portal_context() const {
    return call_core(handle_, "campus_portal_context");
}
bool CoreService::prepare_stop() { return call_core(handle_, "prepare_stop").get<bool>(); }
void CoreService::cancel_stop() noexcept {
    try {
        call_core(handle_, "cancel_stop");
    } catch (...) {
    }
}
bool CoreService::flush_now(std::chrono::milliseconds timeout) {
    return call_core(handle_, "flush_now", {{"timeout_ms", timeout.count()}}).get<bool>();
}
void CoreService::on_flush_requested() noexcept { pt_core_service_notify(handle_, 8, 0, 0, 0); }
void CoreService::request(Json request, std::function<void(Json)> reply) {
    submit_request(handle_, false, request, std::move(reply));
}
void CoreService::save_campus_snapshot(Json snapshot, std::function<void(Json)> reply) {
    submit_request(handle_, true, snapshot, std::move(reply));
}
bool CoreService::capture_enabled() const noexcept {
    return pt_core_service_capture_enabled(handle_);
}
void CoreService::on_ready(HWND window) noexcept {
    pt_core_service_notify(handle_, 0, reinterpret_cast<std::uintptr_t>(window), 0, 0);
}
void CoreService::on_keyboard(std::uintptr_t device, USHORT scan, USHORT flags, USHORT vk,
                              std::int64_t minute) noexcept {
    pt_core_service_keyboard(handle_, device, scan, flags, vk, minute);
}
void CoreService::on_tick(const MouseMonitor &mouse) noexcept {
    pt_core_service_on_tick(handle_, mouse.native_handle());
}
void CoreService::on_reset() noexcept { pt_core_service_notify(handle_, 2, 0, 0, 0); }
void CoreService::on_input_metrics(std::uint64_t mouse, std::uint64_t keyboard,
                                   std::uint64_t errors) noexcept {
    pt_core_service_notify(handle_, 9, mouse, keyboard, errors);
}
void CoreService::on_device_removed(std::uintptr_t device) noexcept {
    pt_core_service_notify(handle_, 3, device, 0, 0);
}
void CoreService::on_session_locked(bool locked) noexcept {
    pt_core_service_notify(handle_, 4, locked ? 1 : 0, 0, 0);
}
void CoreService::on_power_suspended(bool suspended) noexcept {
    pt_core_service_notify(handle_, 5, suspended ? 1 : 0, 0, 0);
}
void CoreService::on_registration_error(unsigned long error) noexcept {
    pt_core_service_notify(handle_, 6, error, 0, 0);
}
void CoreService::on_session_status(bool registered, unsigned long error) noexcept {
    pt_core_service_notify(handle_, 7, registered ? 1 : 0, error, 0);
}
} // namespace pulsetrace
