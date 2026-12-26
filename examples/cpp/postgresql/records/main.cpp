#include <fury/postgres.hpp>
#include <cstdint>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <optional>
#include <string>
#include <vector>

struct User {
    std::int64_t id;
    std::string display_name;
    fury::Bytes payload;
    std::optional<std::string> note;
    FURY_MODEL(User, FURY_FIELD(User, id), FURY_FIELD(User, display_name),
               FURY_FIELD(User, payload), FURY_FIELD(User, note));

    bool operator==(const User&) const = default;
};

constexpr auto query = R"(SELECT display_name, note, payload, id FROM (VALUES
    (9007199254740993::bigint, 'Ada'::text, decode('', 'hex'), $2),
    (9007199254740994::bigint, 'Лин'::text, decode('00ff', 'hex'), ''::text),
    (9007199254740995::bigint, 'Мира'::text, decode('01', 'hex'), 'Повтор')
) AS users(id, display_name, payload, note) WHERE id >= $1 ORDER BY id)";

bool rejects(const auto& fetch) {
    try {
        fetch();
    } catch (const fury::Error&) {
        return true;
    }
    return false;
}

int main() {
    const char* url = std::getenv("FURY_TEST_DATABASE_URL");
    if (url == nullptr) {
        std::cerr << "Set FURY_TEST_DATABASE_URL to your disposable PostgreSQL instance\n";
        return 2;
    }
    if (!rejects([&] { fury::Postgres::connect_timed(url, 1, 0, 100); })) return 1;
    if (!rejects([&] { fury::Postgres::connect_timed(url, 1, 100, 2147483648u); })) return 1;
    {
        fury::Postgres legacy(url, 1);
        if (legacy.execute("SELECT 1") != 1) return 1;
    }
    auto db = fury::Postgres::connect_timed(url, 1, 2000, 250);
    try {
        db.execute("SELECT pg_sleep(2)");
        return 1;
    } catch (const fury::Error& error) {
        if (error.status != FURY_DATABASE_ERROR) return 1;
    }
    fury::Codec<User> codec;
    constexpr std::int64_t minimum_id = 9'007'199'254'740'993;
    const std::optional<std::string> null_note;
    db.execute("CREATE TEMP TABLE submitted_laps (id bigint PRIMARY KEY)");
    if (db.execute("INSERT INTO submitted_laps VALUES ($1)", minimum_id) != 1) return 1;

    const std::vector<User> expected{
        {minimum_id, "Ada", {}, std::nullopt},
        {minimum_id + 1, "Лин", {0, 255}, ""},
        {minimum_id + 2, "Мира", {1}, "Повтор"},
    };
    const auto users = db.fetch_all(codec, query, 3, minimum_id, null_note);
    const auto page = db.fetch_page(codec, query, 3, minimum_id, null_note);
    if (users != expected || codec.decode_page(page, 3) != expected) return 1;
    if (db.fetch_one(codec, query, minimum_id + 2, null_note) != expected.back()) return 1;
    for (const auto lower_bound : {minimum_id, minimum_id + 3}) {
        if (!rejects([&] { db.fetch_one(codec, query, lower_bound, null_note); })) return 1;
    }
    if (!rejects([&] { db.fetch_all(codec, query, 2, minimum_id, null_note); })) return 1;
    if (!rejects([&] { db.fetch_page(codec, query, 2, minimum_id, null_note); })) return 1;
    if (db.fetch_all(codec, query, 100'000, minimum_id, null_note) != expected) return 1;
    if (!rejects([&] { db.fetch_all(codec, query, 100'001, minimum_id, null_note); })) return 1;
    if (!rejects([&] { db.fetch_page(codec, query, 100'001, minimum_id, null_note); })) return 1;
    if (!db.fetch_all(codec, query, 0, minimum_id + 3, null_note).empty()) return 1;

    if (const char* path = std::getenv("FURY_TEST_PAGE_OUTPUT")) {
        std::ofstream output(path, std::ios::binary);
        output.write(reinterpret_cast<const char*>(page.data()), page.size());
        output.close();
        if (!output) return 1;
    }
    std::cout << page.size() << " bytes\n";
    for (const auto& user : users) {
        std::cout << user.id << ' ' << user.display_name << '\n';
    }
}
