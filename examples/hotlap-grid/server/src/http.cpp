#include <hotlap/digest.hpp>
#include <hotlap/http.hpp>
#include <hotlap/steam.hpp>
#include <hotlap/validate.hpp>

#include <fstream>
#include <iostream>
#include <nlohmann/json.hpp>

namespace hotlap {
namespace {
using httplib::Request;
using httplib::Response;
using Json = nlohmann::json;

void send(Response& response, const Json& value, int status = 200) {
    response.status = status;
    response.set_content(value.dump(), "application/json; charset=utf-8");
}

std::string query(const Request& request, const char* key) {
    if (request.get_param_value_count(key) != 1) throw HttpError(400, "Проверь параметры запроса");
    return request.get_param_value(key);
}

Json input(const Request& request) {
    if (!request.get_header_value("Content-Type").starts_with("application/json"))
        throw HttpError(415, "Ожидается JSON");
    auto body = Json::parse(request.body, nullptr, false);
    if (!body.is_object()) throw HttpError(400, "Не удалось прочитать поля формы");
    return body;
}

std::string text(const Json& value, const char* key) {
    const auto member = value.find(key);
    if (member == value.end() || !member->is_string()) throw HttpError(422, "Заполни все поля формы");
    return member->get<std::string>();
}

std::string id_at(const Request& request, const char* key) {
    const auto id = query(request, key);
    if (!hex_token(id, 32)) throw HttpError(422, "Некорректный идентификатор заезда");
    return id;
}

Pilot auth(const Store& store, const Request& request, bool for_upload = false) {
    auto token = cookie(request, "hotlap_session");
    bool device = false;
    if (for_upload && request.has_header("Authorization")) {
        const auto header = request.get_header_value("Authorization");
        if (!header.starts_with("Bearer ")) throw HttpError(401, "Нужен код помощника");
        token = header.substr(7);
        device = true;
    }
    const auto user = store.session(token, device);
    if (!user) throw HttpError(401, "Войди через Steam, чтобы продолжить");
    return *user;
}

Json data(const Circuit& c) {
    return {{"id", c.id}, {"track", c.track}, {"track_id", c.track_id},
            {"layout", c.layout}, {"car", c.car}, {"revision", c.revision}};
}

Json data(const Lap& lap) {
    return {{"id", lap.id}, {"circuit_id", lap.circuit_id}, {"pilot", lap.pilot},
            {"track", lap.track}, {"layout", lap.layout}, {"car", lap.car},
            {"lap_ms", lap.lap_ms}, {"published_ms", lap.published_ms}};
}

template<class T>
Json list(const std::vector<T>& records) {
    auto rows = Json::array();
    for (const auto& record : records) rows.push_back(data(record));
    return rows;
}

void asset(httplib::Server& server, const std::string& route, const std::filesystem::path& path,
           const char* type, bool cache) {
    std::ifstream file(path, std::ios::binary);
    if (!file) throw std::runtime_error("Missing frontend asset " + path.filename().string());
    const std::string bytes{std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>()};
    const auto tag = "\"" + sha256(bytes).substr(0, 24) + "\"";
    server.Get(route, [=](const Request& request, Response& response) {
        response.set_header("ETag", tag);
        response.set_header("Cache-Control", cache ? "public, max-age=300" : "no-cache");
        if (request.get_header_value("If-None-Match") == tag) response.status = 304;
        else response.set_content(bytes, type);
    });
}

void protect(httplib::Server& server, const Config& config) {
    server.new_task_queue = [] { return new httplib::ThreadPool(4, 4, 64); };
    server.set_tcp_nodelay(true);
    server.set_payload_max_length(max_ghost_bytes);
    server.set_read_timeout(10);
    server.set_write_timeout(10);
    server.set_keep_alive_timeout(2);
    server.set_keep_alive_max_count(50);
    server.set_default_headers({
        {"X-Content-Type-Options", "nosniff"}, {"Referrer-Policy", "same-origin"},
        {"Content-Security-Policy", "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; "
            "form-action 'self'; object-src 'none'"}
    });
    server.set_pre_routing_handler([&](const Request& request, Response& response) {
        if (request.get_header_value("Host") != config.host) {
            send(response, {{"error", "Проверь адрес Hotlap Grid"}}, 400);
            return httplib::Server::HandlerResponse::Handled;
        }
        if (request.path.starts_with("/api/") || request.path.starts_with("/auth/"))
            response.set_header("Cache-Control", "no-store");
        if (request.method == "POST") {
            const bool upload = request.path == "/api/laps";
            if (!(upload && request.has_header("Authorization")) &&
                request.get_header_value("Origin") != config.origin) {
                send(response, {{"error", "Запрос отправлен с другого сайта"}}, 403);
                return httplib::Server::HandlerResponse::Handled;
            }
            if (!upload) {
                const auto length = request.get_header_value("Content-Length");
                if (request.has_header("Transfer-Encoding") || (!length.empty() && !integer(length, 0, 4096))) {
                    send(response, {{"error", "Форма слишком большая"}}, 413);
                    return httplib::Server::HandlerResponse::Handled;
                }
            }
        }
        return httplib::Server::HandlerResponse::Unhandled;
    });
    server.set_exception_handler([](const Request&, Response& response, std::exception_ptr error) {
        try {
            std::rethrow_exception(error);
        } catch (const HttpError& problem) {
            send(response, {{"error", problem.what()}}, problem.status);
        } catch (...) {
            std::cerr << "Hotlap request failed internally\n";
            send(response, {{"error", "Не удалось выполнить запрос. Попробуй позже"}}, 500);
        }
    });
}

void mount_profile(httplib::Server& server, const Config& config, const Store& store) {
    server.Get("/api/session", [&](const Request& request, Response& response) {
        const auto user = store.session(cookie(request, "hotlap_session"));
        send(response, {{"pilot", user ? Json{{"id", user->id}, {"name", user->name}} : Json(nullptr)}});
    });
    server.Post("/api/logout", [&](const Request& request, Response& response) {
        store.close_session(cookie(request, "hotlap_session"));
        set_cookie(response, "hotlap_session", "", 0, config);
        response.status = 204;
    });
    server.Post("/api/profile", [&](const Request& request, Response& response) {
        const auto user = auth(store, request);
        const auto name = text(input(request), "name");
        if (!display_name(name)) throw HttpError(422, "Имя должно содержать от 1 до 120 байт");
        store.rename(user, name);
        send(response, {{"name", name}});
    });
    server.Post("/api/device", [&](const Request& request, Response& response) {
        const auto token = store.pair_device(auth(store, request));
        send(response, {{"token", token}, {"hours", 24}}, 201);
    });
    server.Post("/api/device/revoke", [&](const Request& request, Response& response) {
        store.forget_devices(auth(store, request));
        response.status = 204;
    });
}

void mount_laps(httplib::Server& server, const Store& store, const Ghosts& ghosts) {
    server.Get("/api/overview", [&](const Request&, Response& response) {
        send(response, {{"circuits", list(store.circuits(""))}, {"recent", list(store.recent())}});
    });
    server.Get("/api/circuits", [&](const Request& request, Response& response) {
        const auto search = query(request, "q");
        if (search.size() > 120 || (!search.empty() && !display_name(search)))
            throw HttpError(422, "Поисковый запрос слишком длинный");
        send(response, list(store.circuits(search)));
    });
    server.Get("/api/circuit", [&](const Request& request, Response& response) {
        const auto circuit = store.circuit(id_at(request, "id"));
        if (!circuit) throw HttpError(404, "Заезд не найден");
        send(response, data(*circuit));
    });
    server.Post("/api/circuits", [&](const Request& request, Response& response) {
        (void)auth(store, request);
        const auto body = input(request);
        Circuit circuit{"", text(body, "track"), text(body, "track_id"), text(body, "layout"),
                        text(body, "car"), text(body, "revision")};
        if (!display_name(circuit.track) || !identifier(circuit.track_id) || !identifier(circuit.layout) ||
            !identifier(circuit.car) || !identifier(circuit.revision))
            throw HttpError(422, "Для идентификаторов подойдут латиница, цифры, дефис, точка и подчёркивание");
        const auto created = store.add_circuit(std::move(circuit));
        if (!created) throw HttpError(409, "Заезд с этой версией уже есть");
        send(response, data(*created), 201);
    });
    server.Get("/api/board", [&](const Request& request, Response& response) {
        const auto id = id_at(request, "circuit");
        if (!store.has_circuit(id)) throw HttpError(404, "Заезд не найден");
        if (request.get_header_value("Accept") == "application/vnd.fury") {
            const auto body = store.wire_board(id);
            const auto* start = body.empty() ? "" : reinterpret_cast<const char*>(body.data());
            response.set_content(start, body.size(), "application/vnd.fury");
        } else {
            send(response, list(store.board(id)));
        }
    });
    server.Post("/api/laps", [&](const Request& request, Response& response, const httplib::ContentReader& read) {
        const auto user = auth(store, request, true);
        const auto circuit = id_at(request, "circuit");
        const auto extension = query(request, "extension");
        const auto lap_ms = integer(query(request, "lap_ms"), 1000, 3599999);
        if (!lap_ms) throw HttpError(422, "Некорректное время круга");
        if (!store.has_circuit(circuit)) throw HttpError(404, "Заезд не найден");
        if (request.get_header_value("Content-Type") != "application/octet-stream" ||
            request.has_header("Content-Encoding")) throw HttpError(415, "Ожидается исходный ghost-файл");
        const auto ghost = ghosts.save(extension, [&](const auto& sink) {
            return read([&](const char* chunk, std::size_t length) { return sink({chunk, length}); });
        });
        const Key attempt{random_id()};
        const auto receipt = store.add_lap(attempt, user, circuit, ghost, *lap_ms);
        if (receipt.outcome == "conflict") throw HttpError(409, "Для этого ghost уже указано другое время");
        if (receipt.outcome == "limited") throw HttpError(429, "За сутки можно отправить до 100 попыток");
        const bool created = receipt.outcome == "created";
        send(response, {{"id", receipt.id}, {"created", created}}, created ? 201 : 200);
    });
    server.Get("/api/ghost", [&](const Request& request, Response& response) {
        const auto id = id_at(request, "lap");
        const auto ghost = store.ghost(id);
        if (!ghost) throw HttpError(404, "Ghost-файл не найден");
        const auto file = ghosts.file(ghost->digest);
        std::error_code error;
        if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(file, error)) ||
            std::filesystem::file_size(file, error) != static_cast<std::uintmax_t>(ghost->size))
            throw HttpError(404, "Ghost-файл не найден");
        response.set_header("Content-Disposition", "attachment; filename=\"hotlap-" + id + ghost->extension + "\"");
        response.set_file_content(file.string(), "application/octet-stream");
    });
}
}

void mount_http(httplib::Server& server, const Config& config, const Store& store, const Ghosts& ghosts) {
    protect(server, config);
    asset(server, "/", config.web / "index.html", "text/html; charset=utf-8", false);
    asset(server, "/styles.css", config.web / "styles.css", "text/css; charset=utf-8", true);
    asset(server, "/app.js", config.web / "app.js", "text/javascript; charset=utf-8", true);
    asset(server, "/track.webp", config.web / "track.webp", "image/webp", true);
    server.Get("/api/health", [](const Request&, Response& response) {
        send(response, {{"status", "ok"}});
    });
    mount_steam(server, config, store);
    mount_profile(server, config, store);
    mount_laps(server, store, ghosts);
}
}
