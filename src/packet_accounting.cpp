#include "pulsetrace/rust_core.hpp"
namespace pulsetrace {
PacketCount account_packet(std::span<const std::uint8_t> header, std::uint32_t wire,
                           const std::array<std::uint8_t, 6>& mac, int link) noexcept {
    PacketCount result;
    pt_account_packet(header.data(), header.size(), wire, &mac, link, &result);
    return result;
}
}
