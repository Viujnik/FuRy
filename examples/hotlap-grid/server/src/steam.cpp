#include <hotlap/digest.hpp>
#include <hotlap/steam.hpp>
#include <hotlap/validate.hpp>

#include <algorithm>
#include <chrono>
#include <sstream>

namespace hotlap {
namespace {
constexpr std::string_view steam_url = "https://steamcommunity.com/openid/login";
constexpr std::string_view ns = "http://specs.openid.net/auth/2.0";
constexpr std::string_view select_id = "http://specs.openid.net/auth/2.0/identifier_select";

std::string callback(const Config& config, std::string_view state) {
    return config.origin + "/auth/steam/callback?state=" + std::string(state);
}

std::string url_component(std::string_view value) {
    std::string out;
    constexpr std::string_view hex = "0123456789ABCDEF";
    for (const unsigned char c : value) {
        if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') ||
            c == '-' || c == '_' || c == '.' || c == '~') out.push_back(static_cast<char>(c));
        else { out.push_back('%'); out.push_back(hex[c >> 4]); out.push_back(hex[c & 15]); }
    }
    return out;
}

std::string get(const httplib::Request& request, const char* key) {
    return request.get_param_value_count(key) == 1 ? request.get_param_value(key) : std::string{};
}

bool valid_nonce(std::string_view s) {
    using namespace std::chrono;
    if (s.size() < 20 || s.size() > 255 || s[4] != '-' || s[7] != '-' || s[10] != 'T' ||
        s[13] != ':' || s[16] != ':' || s[19] != 'Z') return false;
    if (!std::ranges::all_of(s.substr(20), [](unsigned char ch) { return ch >= 33 && ch <= 126; }))
        return false;
    const auto y = integer(s.substr(0, 4), 2020, 9999), m = integer(s.substr(5, 2), 1, 12);
    const auto d = integer(s.substr(8, 2), 1, 31), h = integer(s.substr(11, 2), 0, 23);
    const auto min = integer(s.substr(14, 2), 0, 59), sec = integer(s.substr(17, 2), 0, 59);
    if (!y || !m || !d || !h || !min || !sec) return false;
    const year_month_day date{year(static_cast<int>(*y)), month(static_cast<unsigned>(*m)), day(static_cast<unsigned>(*d))};
    if (!date.ok()) return false;
    const auto issued = sys_days(date) + hours(*h) + minutes(*min) + seconds(*sec);
    const auto elapsed = system_clock::now() - issued;
    return elapsed >= -seconds(60) && elapsed <= minutes(10);
}

std::string steam_id(std::string_view claim) {
    constexpr std::string_view https = "https://steamcommunity.com/openid/id/";
    constexpr std::string_view http = "http://steamcommunity.com/openid/id/";
    if (claim.starts_with(https)) claim.remove_prefix(https.size());
    else if (claim.starts_with(http)) claim.remove_prefix(http.size());
    else return {};
    if (claim.size() != 17 || !std::ranges::all_of(claim, [](char c) { return c >= '0' && c <= '9'; }))
        return {};
    return std::string(claim);
}

bool steam_confirms(const httplib::Request& request) {
    httplib::Params params;
    for (const auto& [key, value] : request.params) {
        if (!key.starts_with("openid.")) continue;
        if (request.get_param_value_count(key) != 1 || value.size() > 2048) return false;
        params.emplace(key, value);
    }
    params.erase("openid.mode");
    params.emplace("openid.mode", "check_authentication");
    httplib::SSLClient steam("steamcommunity.com", 443);
    steam.enable_server_certificate_verification(true);
    steam.set_connection_timeout(4);
    steam.set_read_timeout(4);
    steam.set_write_timeout(4);
    steam.set_payload_max_length(4096);
    const auto result = steam.Post("/openid/login", params);
    if (!result) throw HttpError(502, "Не удалось связаться со Steam");
    if (result->status != 200) return false;
    std::istringstream lines(result->body);
    for (std::string line; std::getline(lines, line);) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line == "is_valid:true") return true;
    }
    return false;
}
}

std::string cookie(const httplib::Request& request, std::string_view key) {
    const auto header = request.get_header_value("Cookie");
    auto rest = std::string_view(header);
    while (!rest.empty()) {
        while (rest.starts_with(' ')) rest.remove_prefix(1);
        const auto separator = rest.find(';');
        const auto pair = rest.substr(0, separator);
        const auto eq = pair.find('=');
        if (eq != pair.npos && pair.substr(0, eq) == key) return std::string(pair.substr(eq + 1));
        if (separator == rest.npos) break;
        rest.remove_prefix(separator + 1);
    }
    return {};
}

void set_cookie(httplib::Response& response, std::string_view key, std::string_view value,
                int age, const Config& config) {
    response.set_header("Set-Cookie", std::string(key) + "=" + std::string(value) +
        "; Path=/; Max-Age=" + std::to_string(age) + "; HttpOnly; SameSite=Lax" +
        (config.secure ? "; Secure" : ""));
}

void mount_steam(httplib::Server& server, const Config& config, const Store& store) {
    server.Get("/auth/steam", [&](const httplib::Request&, httplib::Response& response) {
        const auto state = random_token();
        store.start_login(state);
        set_cookie(response, "hotlap_state", state, 600, config);
        response.set_redirect(std::string(steam_url) + "?openid.ns=" + url_component(ns) +
            "&openid.mode=checkid_setup&openid.return_to=" + url_component(callback(config, state)) +
            "&openid.realm=" + url_component(config.origin + "/") +
            "&openid.identity=" + url_component(select_id) + "&openid.claimed_id=" + url_component(select_id), 303);
    });
    server.Get("/auth/steam/callback", [&](const httplib::Request& request, httplib::Response& response) {
        const auto state = get(request, "state");
        if (!hex_token(state, 64) || cookie(request, "hotlap_state") != state || !store.take_login(state))
            throw HttpError(400, "Сеанс входа истёк. Начни вход заново");
        set_cookie(response, "hotlap_state", "", 0, config);
        if (get(request, "openid.mode") == "cancel") {
            response.set_redirect("/", 303);
            return;
        }
        const auto claim = get(request, "openid.claimed_id");
        const auto user = steam_id(claim);
        const auto nonce = get(request, "openid.response_nonce");
        const auto signed_text = "," + get(request, "openid.signed") + ",";
        const auto has_signed = [&](std::string_view key) {
            return signed_text.find("," + std::string(key) + ",") != std::string::npos;
        };
        if (get(request, "openid.ns") != ns || get(request, "openid.mode") != "id_res" ||
            get(request, "openid.op_endpoint") != steam_url || get(request, "openid.return_to") != callback(config, state) ||
            user.empty() || get(request, "openid.identity") != claim || !valid_nonce(nonce) ||
            get(request, "openid.sig").empty() || get(request, "openid.assoc_handle").empty() ||
            !has_signed("op_endpoint") || !has_signed("return_to") || !has_signed("identity") ||
            !has_signed("claimed_id") || !has_signed("response_nonce") || !has_signed("assoc_handle") ||
            !steam_confirms(request) || !store.use_nonce(nonce)) {
            throw HttpError(400, "Steam не подтвердил вход");
        }
        const auto session = store.open_session(user);
        store.close_session(cookie(request, "hotlap_session"));
        set_cookie(response, "hotlap_session", session, 14 * 24 * 3600, config);
        response.set_redirect("/", 303);
    });
}
}
