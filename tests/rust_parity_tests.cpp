#include "pulsetrace/mouse_monitor.hpp"
#include "pulsetrace/keyboard_monitor.hpp"
#include "pulsetrace/packet_accounting.hpp"
#include "reference/mouse_monitor.hpp"
#include "reference/keyboard_monitor.hpp"
#include <algorithm>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace old = pulsetrace_reference;
namespace pt = pulsetrace;
namespace pulsetrace_reference {
pt::PacketCount account_packet(std::span<const std::uint8_t>, std::uint32_t,
                              const std::array<std::uint8_t, 6>&, int) noexcept;
}
namespace {
std::uint64_t seed = 0xe18db7c942a5630fULL;
std::uint64_t random_value() {
    seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; return seed;
}
std::uint64_t checks{};
void check(bool value, const char* what) {
    ++checks;
    if (!value) throw std::runtime_error(what);
}
template<class A, class B> void compare_counts(const A& a, const B& b) {
    for (std::size_t i = 0; i < 5; ++i) {
        check(a.clicks[i] == b.clicks[i], "mouse click parity");
        check(a.temporal_double_clicks[i] == b.temporal_double_clicks[i], "mouse pairing parity");
    }
    check(a.wheel_up_events == b.wheel_up_events && a.wheel_down_events == b.wheel_down_events &&
          a.wheel_up_delta == b.wheel_up_delta && a.wheel_down_delta == b.wheel_down_delta &&
          a.horizontal_events == b.horizontal_events && a.horizontal_delta == b.horizontal_delta,
          "mouse wheel parity");
}
void compare_mouse(const pt::MouseMonitor& a, const old::MouseMonitor& b) {
    for (std::size_t source = 0; source < pt::source_count; ++source)
        compare_counts(a.lifetime()[source], b.lifetime()[source]);
    const auto& x = a.diagnostics(); const auto& y = b.diagnostics();
    check(x.samples == y.samples && x.state_capacity_events == y.state_capacity_events &&
          x.duplicate_downs == y.duplicate_downs && x.expired_bucket_events == y.expired_bucket_events &&
          x.invalid_samples == y.invalid_samples, "mouse diagnostics parity");
    check(a.latest_minute() == b.latest_minute(), "latest minute parity");
    for (const auto width : {1, 60, 1440}) {
        const auto from = std::max<std::int64_t>(0, a.latest_minute() - 300);
        const auto to = from + 301;
        const auto rows = a.query(from, to, static_cast<pt::Resolution>(width));
        const auto reference = b.query(from, to, static_cast<old::Resolution>(width));
        check(rows.size() == reference.size(), "mouse query size parity");
        for (std::size_t i = 0; i < rows.size(); ++i) {
            check(rows[i].utc_minute == reference[i].utc_minute, "mouse query UTC parity");
            for (std::size_t source = 0; source < pt::source_count; ++source)
                compare_counts(rows[i].sources[source], reference[i].sources[source]);
        }
    }
}
void mice() {
    for (std::size_t retention : {1, 2, 120, 1440, 10080}) {
        pt::MouseMonitor current(retention); old::MouseMonitor reference(retention);
        for (std::uint64_t i = 0; i < 24000; ++i) {
            const auto n = random_value();
            pt::MouseSample sample{static_cast<std::uintptr_t>(n % 70), i * 11,
                static_cast<std::int64_t>(n % 400) + static_cast<std::int64_t>(i / 100),
                static_cast<std::uint16_t>((n >> 16) & 0xffff),
                static_cast<std::int16_t>(n >> 32), static_cast<pt::Source>((n >> 48) % 7)};
            if (i % 19 == 0) sample.flags = 0;
            if (i % 23 == 0) sample.utc_minute = -1;
            if (i % 29 == 0) sample.monotonic_ms = 0;
            current.consume(sample);
            reference.consume({sample.device, sample.monotonic_ms, sample.utc_minute, sample.flags,
                               sample.wheel_delta, static_cast<old::Source>(sample.source)});
            if (i % 43 == 0) { current.remove_device(n % 70); reference.remove_device(n % 70); }
            if (i % 101 == 0) { current.reset_pairing(); reference.reset_pairing(); }
            if (i % 503 == 0) {
                const auto timeout = static_cast<std::uint32_t>(n % 1001);
                current.set_double_click_ms(timeout); reference.set_double_click_ms(timeout);
            }
            if (i % 997 == 0) compare_mouse(current, reference);
        }
        compare_mouse(current, reference);
        // Existing host replaces these objects on reset; storage must keep value semantics.
        auto copied = current; auto old_copy = reference;
        copied.consume({1, 300000, 800, 1, 0, pt::Source::DeviceReported});
        old_copy.consume({1, 300000, 800, 1, 0, old::Source::DeviceReported});
        compare_mouse(copied, old_copy);
        compare_mouse(current, reference);
    }
}
void compare_keys(const pt::KeyboardMonitor& a, const old::KeyboardMonitor& b) {
    check(a.total() == b.total(), "keyboard total parity");
    check(a.state_capacity_events() == b.state_capacity_events(), "keyboard capacity parity");
    const auto& x = a.minutes(); const auto& y = b.minutes();
    check(x.size() == y.size(), "keyboard retention parity");
    for (std::size_t i = 0; i < x.size(); ++i) {
        check(x[i].minute == y[i].minute && x[i].presses == y[i].presses &&
              x[i].repeats == y[i].repeats, "keyboard minute parity");
    }
}
void keyboards() {
    pt::KeyboardMonitor current; old::KeyboardMonitor reference;
    for (std::uint64_t i = 0; i < 200000; ++i) {
        const auto n = random_value();
        const auto device = static_cast<std::uintptr_t>(n % 70);
        const auto scan = static_cast<std::uint16_t>((n >> 16) % 270);
        const auto flags = static_cast<std::uint16_t>((n >> 32) % 16);
        const auto vk = static_cast<std::uint16_t>((n >> 48) % 256);
        const auto minute = static_cast<std::int64_t>(i / 1000) - 1;
        current.consume(device, scan, flags, vk, minute);
        reference.consume(device, scan, flags, vk, minute);
        if (i % 997 == 0) { current.remove_device(device); reference.remove_device(device); }
        if (i % 10007 == 0) { current.reset_state(); reference.reset_state(); }
        if (i % 991 == 0) compare_keys(current, reference);
    }
    compare_keys(current, reference);
    auto copy = current; auto old_copy = reference;
    copy.consume(1, 69, 4, 0x13, 300); old_copy.consume(1, 69, 4, 0x13, 300);
    compare_keys(copy, old_copy); compare_keys(current, reference);
}
void packets() {
    const std::array<std::uint8_t, 6> mac{2, 1, 2, 3, 4, 5};
    std::array<std::uint64_t, 8> outcomes{};
    for (unsigned i = 0; i < 200000; ++i) {
        std::array<std::uint8_t, 128> header{};
        for (auto& byte : header) byte = static_cast<std::uint8_t>(random_value());
        const auto n = random_value();
        const int link = i % 7 == 0 ? 101 : i % 3 == 0 ? 105 : 1;
        unsigned offset = 14;
        if (link == 105) {
            header[0] = (n & 1) ? 8 : 0x88;
            header[1] = static_cast<std::uint8_t>(n >> 8);
            offset = header[0] == 8 ? 24 : (header[1] & 0x80) ? 30 : 26;
            header[24] &= 0x7f;
            std::copy(mac.begin(), mac.end(), header.begin() + ((n & 2) ? 10 : 4));
            std::copy_n(std::array<std::uint8_t, 6>{0xaa, 0xaa, 3, 0, 0, 0}.begin(), 6, header.begin() + offset);
            offset += 8;
        } else {
            std::copy(mac.begin(), mac.end(), header.begin() + ((n & 2) ? 6 : 0));
            if (i % 4 == 0) { header[12] = 0x81; header[13] = 0; offset += 4; }
            if (i % 8 == 0) { header[16] = 0x88; header[17] = 0xa8; offset += 4; }
        }
        if (i % 11 == 0) {
            // Neither address matches and destination is unicast.
            header[0] = 4; header[6] = 4; header[4] = 4; header[10] = 4;
        }
        if (i % 31 == 0) {
            std::copy(mac.begin(), mac.end(), header.begin() + (link == 105 ? 4 : 0));
            std::copy(mac.begin(), mac.end(), header.begin() + (link == 105 ? 10 : 6));
        }
        const std::array<unsigned, 8> ethers{0x800, 0x86dd, 0x806, 100, 0x8864, 0x8847, 0x8100, 0x800};
        const auto ether = ethers[(n >> 16) % ethers.size()];
        header[offset - 2] = static_cast<std::uint8_t>(ether >> 8);
        header[offset - 1] = static_cast<std::uint8_t>(ether);
        header[offset] = ether == 0x86dd ? 0x60 : 0x45;
        header[offset + 2] = 0; header[offset + 3] = 60;
        header[offset + 4] = 0; header[offset + 5] = i % 17 == 0 ? 0 : 20;
        header[offset + 6] = i % 19 == 0 ? 59 : 6;
        if (i % 13 == 0) header[offset] = static_cast<std::uint8_t>(n);
        const auto length = static_cast<std::size_t>((n >> 32) % 129);
        const auto wire = i % 2 == 0 ? offset + 60 : static_cast<unsigned>((n >> 48) % 150);
        const auto view = std::span(header).first(length);
        const auto a = pt::account_packet(view, wire, mac, link);
        const auto b = old::account_packet(view, wire, mac, link);
        check(a.result == b.result && a.family == b.family && a.upload == b.upload &&
              a.ip_bytes == b.ip_bytes && a.header_offset == b.header_offset, "packet classification parity");
        ++outcomes[static_cast<std::size_t>(a.result)];
    }
    // A true empty span can carry nullptr; the FFI must not create a null Rust slice.
    check(pt::account_packet({}, 0, mac).result == pt::PacketResult::truncated, "null empty span");
    check(std::all_of(outcomes.begin(), outcomes.end(), [](auto n) { return n != 0; }),
          "differential corpus reaches every packet outcome");
}
}
int main() {
    try {
        mice(); keyboards(); packets();
        std::cout << checks << " C++/Rust parity checks passed (520000 synthetic input/packet cases)\n";
        return 0;
    } catch (const std::exception& e) { std::cerr << e.what() << '\n'; return 1; }
}
