#include <hotlap/digest.hpp>
#include <hotlap/validate.hpp>
#include <hotlap/watch.hpp>
#include <httplib.h>
#include <nlohmann/json.hpp>

#include <array>
#include <chrono>
#include <cstdio>
#include <fstream>
#include <iostream>
#include <mutex>
#include <thread>

namespace hotlap {
namespace {
using Json = nlohmann::json;
using httplib::Request;
using httplib::Response;

constexpr char page[] = R"HTML(<!doctype html>
<html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Hotlap Grid · Помощник</title>
<style>
:root{color-scheme:light dark}body{font:16px/1.5 system-ui,sans-serif;max-width:36rem;margin:10vh auto;padding:0 1.25rem}
h1{font-size:2rem}form,label{display:grid;gap:.45rem}form{gap:1rem}input,button{font:inherit;padding:.6rem;border-radius:.4rem;border:1px solid #888}
button{color:white;background:#9c3120;cursor:pointer;font-weight:650}button:disabled{opacity:.5;cursor:default}
pre{white-space:pre-wrap;overflow-wrap:anywhere;border-block:1px solid #888;padding:1rem 0}p{margin:.5rem 0 1rem}
</style>
<h1>Помощник Hotlap Grid</h1>
<p>Оставь окно открытым, пока едешь. Когда игра обновит ghost, здесь появится имя файла.</p>
<pre id="ghost" aria-live="polite">Ждём новый круг…</pre>
<form id="send">
<label>ID заезда<input name="circuit" placeholder="Из карточки трассы на сайте" required maxlength="32"></label>
<label>Время круга<input name="lap" placeholder="1:24.591" required maxlength="9"></label>
<label>Код помощника<input name="token" type="password" placeholder="Из профиля на сайте" required minlength="64" maxlength="64" autocomplete="off"></label>
<button disabled id="publish">Отправить ghost</button>
</form>
<p id="status" role="status"></p><script src="/watch.js" defer></script>
)HTML";

constexpr char script[] = R"JS(
const ghost=document.getElementById("ghost"), form=document.getElementById("send"),
      publish=document.getElementById("publish"), status=document.getElementById("status");
let selected="", sending=false;
async function refresh(){
  try{
    const reply=await fetch("/pending"); if(!reply.ok) return;
    const data=await reply.json();
    selected=data.id || "";
    ghost.textContent=data.error || data.file || "Ждём новый круг…";
    publish.disabled=!selected || sending;
  }catch{}
}
form.addEventListener("submit",async event=>{
  event.preventDefault(); if(sending||!selected)return;
  sending=true; publish.disabled=true; status.textContent="Отправляем…";
  try{
    const body=new URLSearchParams(new FormData(form));
    body.set("id",selected);
    const reply=await fetch("/publish",{method:"POST",body});
    const result=await reply.json();
    status.textContent=reply.ok?"Ghost опубликован":"Ошибка. "+result.error;
  }catch{status.textContent="Связь прервалась. Попробуй ещё раз";}
  finally{sending=false; await refresh();}
});
refresh(); setInterval(refresh,1500);
)JS";

void reply(Response& response, int status, const Json& value) {
    response.status = status;
    response.set_content(value.dump(), "application/json; charset=utf-8");
}

std::unique_ptr<std::FILE, decltype(&std::fclose)> snapshot(const GhostFile& expected) {
    if (describe(expected.path) != expected) throw std::runtime_error("Файл изменился. Дождись следующего обновления");
    std::ifstream input(expected.path, std::ios::binary);
    std::unique_ptr<std::FILE, decltype(&std::fclose)> output(std::tmpfile(), std::fclose);
    if (!input || !output) throw std::runtime_error("Не удалось открыть ghost");
    std::array<char, 32768> bytes;
    auto remaining = expected.size;
    while (remaining > 0) {
        const auto length = static_cast<std::size_t>(std::min<std::uintmax_t>(bytes.size(), remaining));
        if (!input.read(bytes.data(), static_cast<std::streamsize>(length)) ||
            std::fwrite(bytes.data(), 1, length, output.get()) != length)
            throw std::runtime_error("Файл изменился или диск недоступен");
        remaining -= length;
    }
    if (input.peek() != std::char_traits<char>::eof() || describe(expected.path) != expected)
        throw std::runtime_error("Файл изменился. Дождись следующего обновления");
    if (std::fflush(output.get()) != 0) throw std::runtime_error("Не удалось записать копию ghost");
    return output;
}

bool upload(const WatchOptions& options, const GhostFile& file, const std::string& circuit,
            std::int64_t lap_ms, const std::string& token) {
    auto data = snapshot(file);
    httplib::Client client(options.site);
    client.enable_server_certificate_verification(true);
    client.set_connection_timeout(4);
    client.set_read_timeout(10);
    client.set_write_timeout(10);
    client.set_payload_max_length(4096);
    const auto path = "/api/laps?circuit=" + circuit + "&lap_ms=" + std::to_string(lap_ms) +
                      "&extension=" + extension(file.path);
    const auto result = client.Post(path, {{"Authorization", "Bearer " + token}}, file.size,
        [&](std::size_t offset, std::size_t length, httplib::DataSink& sink) {
            std::array<char, 32768> bytes;
            if (std::fseek(data.get(), static_cast<long>(offset), SEEK_SET) != 0) return false;
            while (length > 0) {
                const auto count = std::min(length, bytes.size());
                if (std::fread(bytes.data(), 1, count, data.get()) != count || !sink.write(bytes.data(), count)) return false;
                length -= count;
            }
            return true;
        }, "application/octet-stream");
    if (!result) throw std::runtime_error("Сайт недоступен");
    if (result->status == 200 || result->status == 201) return true;
    const auto body = Json::parse(result->body, nullptr, false);
    if (body.is_object() && body.contains("error") && body["error"].is_string())
        throw std::runtime_error(body["error"].get<std::string>());
    return false;
}
}

int dashboard(const WatchOptions& options, const std::function<bool()>& running) {
    httplib::Server server;
    server.new_task_queue = [] { return new httplib::ThreadPool(2, 2, 16); };
    server.set_tcp_nodelay(true);
    const auto host = "127.0.0.1:" + std::to_string(options.port);
    const auto origin = "http://" + host;
    std::mutex guard;
    struct Event {
        GhostFile file;
        std::string id;
        bool operator==(const Event&) const = default;
    };
    std::optional<Event> pending;
    std::string scan_error;
    Watch watch(options.root);
    (void)watch.scan();
    server.set_payload_max_length(2048);
    server.set_read_timeout(5);
    server.set_default_headers({{"Cache-Control", "no-store"}, {"X-Content-Type-Options", "nosniff"},
        {"Content-Security-Policy", "default-src 'self'; style-src 'unsafe-inline'; frame-ancestors 'none'; form-action 'self'"}});
    server.set_pre_routing_handler([&](const Request& request, Response& response) {
        if (request.get_header_value("Host") == host &&
            (request.method != "POST" || request.get_header_value("Origin") == origin))
            return httplib::Server::HandlerResponse::Unhandled;
        reply(response, 403, {{"error", "Открой локальный адрес помощника"}});
        return httplib::Server::HandlerResponse::Handled;
    });
    server.Get("/", [](const Request&, Response& response) { response.set_content(page, "text/html; charset=utf-8"); });
    server.Get("/watch.js", [](const Request&, Response& response) { response.set_content(script, "text/javascript; charset=utf-8"); });
    server.Get("/pending", [&](const Request&, Response& response) {
        const std::lock_guard lock(guard);
        if (!scan_error.empty()) {
            reply(response, 200, {{"file", ""}, {"id", ""}, {"error", scan_error}});
        } else {
            reply(response, 200, {{"file", pending ? utf8(pending->file.path.lexically_relative(options.root)) : ""},
                                  {"id", pending ? pending->id : ""}});
        }
    });
    server.Post("/publish", [&](const Request& request, Response& response) {
        const auto field = [&](const char* key) { return request.get_param_value(key); };
        const auto circuit = field("circuit");
        const auto lap = lap_time(field("lap"));
        const auto token = field("token");
        if (!hex_token(circuit, 32) || !hex_token(token, 64) || !lap) {
            reply(response, 422, {{"error", "Проверь ID, время и код помощника"}});
            return;
        }
        std::optional<Event> selected;
        {
            const std::lock_guard lock(guard);
            if (pending && field("id") == pending->id) selected = pending;
        }
        if (!selected) {
            reply(response, 409, {{"error", "Список обновился. Выбери актуальный ghost"}});
            return;
        }
        try {
            if (!upload(options, selected->file, circuit, *lap, token)) {
                reply(response, 502, {{"error", "Сайт не принял ghost"}});
                return;
            }
            const std::lock_guard lock(guard);
            if (pending == selected) pending.reset();
            reply(response, 200, {{"published", true}});
        } catch (const std::exception& error) {
            reply(response, 409, {{"error", error.what()}});
        }
    });
    if (!server.bind_to_port("127.0.0.1", options.port)) throw std::runtime_error("Cannot bind the watcher port");
    std::jthread thread([&](std::stop_token stop) {
        while (!stop.stop_requested() && running()) {
            std::this_thread::sleep_for(std::chrono::milliseconds(750));
            try {
                const auto changes = watch.scan();
                const std::lock_guard lock(guard);
                scan_error.clear();
                for (const auto& changed : changes) {
                    pending = Event{changed, random_id()};
                    std::cout << "Ghost ready " << utf8(changed.path) << '\n' << std::flush;
                }
            } catch (const std::exception& error) {
                const std::lock_guard lock(guard);
                scan_error = error.what();
            }
        }
        server.stop();
    });
    std::cout << origin << '\n' << std::flush;
    return server.listen_after_bind() ? 0 : 1;
}
}
