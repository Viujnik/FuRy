#include <fury/codec.hpp>
#include <cassert>
#include <limits>

#ifdef FURY_TEST_POSTGRES
#include <fury/postgres.hpp>
#include <cstdlib>

struct Scalar {
    std::optional<std::int64_t> n;
    FURY_MODEL(Scalar, FURY_FIELD(Scalar, n));
};

static void rejects(FuryStatus expected, const auto& operation) {
    try {
        operation();
        assert(false);
    } catch (const fury::Error& error) {
        assert(error.status == expected);
    }
}

static void postgres_contract() {
    const auto* url = std::getenv("FURY_TEST_DATABASE_URL");
    assert(url);
    const fury::Postgres db(url, 1);
    const fury::Codec<Scalar> model;
    for (const auto& [projection, code] : std::array<std::pair<const char*, FuryStatus>, 4>{{
        {"1::bigint AS other", FURY_INVALID_SCHEMA},
        {"1::bigint AS n, 2::bigint AS n", FURY_INVALID_ARGUMENT},
        {"'wrong'::text AS n", FURY_INVALID_SCHEMA},
        {"NULL::text AS n", FURY_INVALID_SCHEMA},
    }}) {
        const auto sql = std::string("SELECT ") + projection + " WHERE $1";
        assert(db.fetch_all(model, sql, 0, false).empty());
        assert(db.fetch_page(model, sql, 0, false).empty());
        rejects(FURY_INVALID_ARGUMENT, [&] { db.fetch_one(model, sql, false); });
        rejects(code, [&] { db.fetch_one(model, sql, true); });
        rejects(code, [&] { db.fetch_all(model, sql, 1, true); });
        rejects(code, [&] { db.fetch_page(model, sql, 1, true); });
    }
    constexpr auto sql = "SELECT $1 AS n";
    assert(db.fetch_one(model, sql, std::int64_t{42}).n == 42);
    assert(db.fetch_one(model, sql, std::int32_t{7}).n == 7);
    assert(!db.fetch_one(model, sql, std::optional<std::int64_t>{}).n);
    constexpr std::uint64_t maximum = std::numeric_limits<std::int64_t>::max();
    assert(db.fetch_one(model, sql, maximum).n == std::numeric_limits<std::int64_t>::max());
    rejects(FURY_INVALID_ARGUMENT, [&] { db.fetch_one(model, sql, maximum + 1); });
    rejects(FURY_INVALID_ARGUMENT, [&] { db.execute(sql, std::numeric_limits<std::uint64_t>::max()); });
    rejects(FURY_INVALID_ARGUMENT, [&] { db.fetch_page(model, "SELECT 1 AS n", 0); });
    rejects(FURY_INVALID_ARGUMENT, [&] { db.fetch_all(model, "SELECT 1 AS n", 100001); });
    assert(db.execute("CREATE TEMP SEQUENCE dispatch") == 0);
    constexpr auto next = "SELECT nextval('dispatch') AS n";
    assert(db.fetch_one(model, next).n == 1);
    assert(db.fetch_all(model, next, 1).at(0).n == 2);
    assert(db.fetch_page(model, next, 1) == model.encode(Scalar{3}));
    assert(db.execute(next) == 1);
    assert(db.fetch_one(model, "SELECT last_value AS n FROM dispatch").n == 4);
    assert(db.execute("CREATE TEMP TABLE counts (id bigint)") == 0);
    assert(db.execute("INSERT INTO counts VALUES (1), (2)") == 2);
    constexpr auto two = "SELECT id AS n FROM counts ORDER BY id";
    rejects(FURY_INVALID_ARGUMENT, [&] { db.fetch_one(model, two); });
    auto rows = db.fetch_all(model, two, 2);
    assert(rows.size() == 2 && rows[0].n == 1 && rows[1].n == 2);
    assert(model.encode_page(rows) == db.fetch_page(model, two, 2));
    assert(db.execute("DELETE FROM counts WHERE false") == 0);
    const auto timed = fury::Postgres::connect_timed(url, 1, 2000, 500);
    constexpr auto delayed = "SELECT i::bigint AS n, repeat('x', 32768) AS pad, "
                             "pg_sleep((i / 4) * 2) FROM generate_series(1, 4) i";
    // The third row flushes the second. The fourth would hit statement_timeout.
    rejects(FURY_INVALID_ARGUMENT, [&] { timed.fetch_one(model, delayed); });
    assert(timed.fetch_one(model, "SELECT 1 AS n").n == 1);
}
#endif

struct Record {
    std::int64_t id;
    FURY_MODEL(Record, FURY_FIELD(Record, id));
};

struct User {
    std::int64_t id;
    std::string display_name;
    std::optional<std::int32_t> points;
    fury::Bytes bytes;
    fury::Date day;
    fury::Timestamp started;
    fury::Uuid uuid;
    std::uint64_t largest;
    FURY_MODEL(User, FURY_FIELD(User, id), FURY_FIELD(User, display_name), FURY_FIELD(User, points),
               FURY_FIELD(User, bytes), FURY_FIELD(User, day), FURY_FIELD(User, started),
               FURY_FIELD(User, uuid), FURY_FIELD(User, largest));
};

int main() {
#ifdef FURY_TEST_POSTGRES
    postgres_contract();
#endif
    const fury::Codec<Record> record;
    const fury::Bytes v2{22, 0, 0, 0, 'F', 2, 2, 'i', 'd', 9, 0, 0, 0, 1, 42, 0, 0, 0, 0, 0, 0, 0};
    assert(record.decode(v2).id == 42);
    const fury::Bytes v3{11, 0, 0, 0, 'F', 3, 2, 'i', 'd', 1, 86};
    assert(record.encode(Record{42}) == v3);
    for (const auto& bytes : {fury::Bytes{6, 0, 0, 0, 'F', 3}, fury::Bytes{22, 0, 0, 0}}) {
        bool rejected = false;
        try {
            record.decode(bytes);
        } catch (const fury::Error& e) {
            rejected = e.status == FURY_INVALID_FRAME;
        }
        assert(rejected);
    }
    bool rejected = false;
    try {
        record.decode_page(v2, 0);
    } catch (const fury::Error& e) {
        rejected = e.status == FURY_INVALID_FRAME;
    }
    assert(rejected);

    const fury::Codec<User> users;
    const std::array rows{
        User{9'007'199'254'740'993, "Лин", -5, {0, 255}, {-1}, {-2}, {1, 2, 0xfe},
             std::numeric_limits<std::uint64_t>::max()},
        User{},
    };
    auto encoded = users.encode_page(rows);
    const auto decoded = users.decode_page(encoded, 2);
    encoded.clear();
    assert(decoded.size() == 2);
    assert(decoded[0].id == rows[0].id);
    assert(decoded[0].display_name == rows[0].display_name && decoded[0].bytes == rows[0].bytes);
    assert(decoded[0].points == -5 && !decoded[1].points && decoded[1].bytes.empty());
    assert(decoded[0].day.days == -1 && decoded[0].started.microseconds == -2);
    assert(decoded[0].uuid == rows[0].uuid && decoded[0].largest == rows[0].largest);
    assert(users.encode_page({}).empty());
}
