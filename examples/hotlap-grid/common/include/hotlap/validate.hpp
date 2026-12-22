#pragma once

#include <cstddef>
#include <cstdint>
#include <optional>
#include <string_view>

namespace hotlap {
inline constexpr std::size_t max_ghost_bytes = 16 * 1024 * 1024;
bool identifier(std::string_view text);
bool hex_token(std::string_view text, std::size_t length);
bool display_name(std::string_view text);
bool ghost_extension(std::string_view text);
std::optional<std::int64_t> integer(std::string_view text, std::int64_t lo, std::int64_t hi);
std::optional<std::int64_t> lap_time(std::string_view text);
bool site_origin(std::string_view value);
}
