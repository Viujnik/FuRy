#include <hotlap/runtime.hpp>
#include <hotlap/validate.hpp>

#include <cstdlib>

namespace hotlap {
namespace {
std::string value(const char* key, const char* fallback = "") {
    if (const auto* setting = std::getenv(key)) return setting;
    return fallback;
}
}

Config Config::read() {
    const auto port = integer(value("HOTLAP_PORT", "8011"), 1, 65535);
    if (!port) throw std::invalid_argument("HOTLAP_PORT requires a valid TCP port");
    auto origin = value("HOTLAP_ORIGIN");
    if (origin.empty()) origin = "http://127.0.0.1:" + std::to_string(*port);
    if (!site_origin(origin)) throw std::invalid_argument("HOTLAP_ORIGIN must be HTTPS or a loopback HTTP address");
    const auto database = value("HOTLAP_DATABASE_URL");
    if (database.empty()) throw std::invalid_argument("Set HOTLAP_DATABASE_URL on the server");
    const auto web = std::filesystem::path(value("HOTLAP_WEB_ROOT"));
    if (!std::filesystem::is_regular_file(web / "index.html"))
        throw std::invalid_argument("HOTLAP_WEB_ROOT must contain the built frontend");
    const auto ghosts = std::filesystem::path(value("HOTLAP_GHOST_DIR"));
    if (ghosts.empty()) throw std::invalid_argument("Set HOTLAP_GHOST_DIR to a private directory");
    const auto secure = origin.starts_with("https://");
    auto host = origin.substr(secure ? 8 : 7);
    return {std::move(origin), std::move(host), database, web, ghosts, static_cast<int>(*port), secure};
}
}
