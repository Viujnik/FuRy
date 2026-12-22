#include <hotlap/validate.hpp>

#include <algorithm>
#include <charconv>

namespace hotlap {
namespace {
bool lower_or_number(char c) {
    return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9');
}
}

bool identifier(std::string_view text) {
    return !text.empty() && text.size() <= 80 && lower_or_number(text.front()) &&
        std::ranges::all_of(text, [](char c) {
            return lower_or_number(c) || c == '_' || c == '-' || c == '.';
        });
}

bool hex_token(std::string_view text, std::size_t length) {
    return text.size() == length && std::ranges::all_of(text, [](char c) {
        return (c >= 'a' && c <= 'f') || (c >= '0' && c <= '9');
    });
}

bool display_name(std::string_view text) {
    return !text.empty() && text.size() <= 120 && text.find_first_not_of(' ') != text.npos &&
        std::ranges::none_of(text, [](unsigned char c) { return c < 32 || c == 127; });
}

bool ghost_extension(std::string_view text) {
    return text == ".gh" || text == ".ghost";
}

std::optional<std::int64_t> integer(std::string_view text, std::int64_t lo, std::int64_t hi) {
    if (text.empty()) return std::nullopt;
    std::int64_t value = 0;
    const auto [end, error] = std::from_chars(text.data(), text.data() + text.size(), value);
    if (error != std::errc{} || end != text.data() + text.size() || value < lo || value > hi)
        return std::nullopt;
    return value;
}

std::optional<std::int64_t> lap_time(std::string_view text) {
    const auto colon = text.find(':');
    if (colon < 1 || colon > 2 || text.size() != colon + 7 || text[colon + 3] != '.') return std::nullopt;
    const auto minutes = integer(text.substr(0, colon), 0, 59);
    const auto seconds = integer(text.substr(colon + 1, 2), 0, 59);
    const auto millis = integer(text.substr(colon + 4, 3), 0, 999);
    if (!minutes || !seconds || !millis) return std::nullopt;
    const auto value = (*minutes * 60 + *seconds) * 1000 + *millis;
    return value >= 1000 ? std::optional(value) : std::nullopt;
}

bool site_origin(std::string_view value) {
    const bool https = value.starts_with("https://");
    if (!https && !value.starts_with("http://")) return false;
    const auto authority = value.substr(https ? 8 : 7);
    const auto colon = authority.find(':');
    const auto host = authority.substr(0, colon);
    if (!https && host != "127.0.0.1" && host != "localhost") return false;
    if (host.empty() || host.size() > 253 || !lower_or_number(host.front()) || !lower_or_number(host.back()) ||
        !std::ranges::all_of(host, [](char c) { return lower_or_number(c) || c == '.' || c == '-'; }))
        return false;
    return colon == authority.npos || integer(authority.substr(colon + 1), 1, 65535).has_value();
}
}
