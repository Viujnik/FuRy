#include <hotlap/digest.hpp>
#include <hotlap/store.hpp>
#include <hotlap/validate.hpp>
#include <utility>

namespace hotlap {
namespace {
constexpr std::string_view list_circuits = R"SQL(
    SELECT id, track, track_id, layout, car, revision
    FROM circuits
    WHERE strpos(lower(track), lower($1::text)) > 0
       OR strpos(track_id, lower($1::text)) > 0 OR strpos(car, lower($1::text)) > 0
       OR $1::text = ''
    ORDER BY track, layout, car, id LIMIT 60
)SQL";

constexpr std::string_view select_board = R"SQL(
    SELECT l.id, l.circuit_id, p.name AS pilot, c.track, c.layout, c.car, l.lap_ms,
           floor(extract(epoch from l.created_at) * 1000)::bigint AS published_ms
    FROM (SELECT * FROM laps WHERE circuit_id = $1
          ORDER BY lap_ms, created_at, id LIMIT 100) l
    JOIN pilots p ON p.id = l.pilot_id JOIN circuits c ON c.id = l.circuit_id
    ORDER BY l.lap_ms, l.created_at, l.id
)SQL";

constexpr std::string_view recent_laps = R"SQL(
    SELECT l.id, l.circuit_id, p.name AS pilot, c.track, c.layout, c.car, l.lap_ms,
           floor(extract(epoch from l.created_at) * 1000)::bigint AS published_ms
    FROM (SELECT * FROM laps ORDER BY created_at DESC, id DESC LIMIT 20) l
    JOIN pilots p ON p.id = l.pilot_id JOIN circuits c ON c.id = l.circuit_id
    ORDER BY l.created_at DESC, l.id DESC
)SQL";

template<class T>
std::optional<T> first(std::vector<T> rows) {
    if (rows.empty()) return std::nullopt;
    return std::move(rows.front());
}
}

void Store::start_login(const std::string& state) const {
    db_.execute("DELETE FROM login_states WHERE expires_at <= now()");
    db_.execute("INSERT INTO login_states(token_hash) VALUES ($1)", sha256(state));
}

bool Store::take_login(const std::string& state) const {
    return db_.execute("DELETE FROM login_states WHERE token_hash = $1 AND expires_at > now()", sha256(state)) == 1;
}

bool Store::use_nonce(const std::string& nonce) const {
    db_.execute("DELETE FROM used_nonces WHERE expires_at <= now()");
    return db_.execute("INSERT INTO used_nonces(token_hash) VALUES ($1) ON CONFLICT DO NOTHING", sha256(nonce)) == 1;
}

std::string Store::open_session(const std::string& steam_id) const {
    const auto session = random_token();
    db_.execute("DELETE FROM sessions WHERE expires_at <= now()");
    db_.execute(R"SQL(
        WITH user_created AS (
            INSERT INTO pilots(id, name) VALUES ($1, $2) ON CONFLICT (id) DO UPDATE SET id = excluded.id
            RETURNING id
        )
        INSERT INTO sessions(token_hash, pilot_id) SELECT $3, id FROM user_created
    )SQL", steam_id, "Пилот " + steam_id.substr(steam_id.size() - 6), sha256(session));
    return session;
}

void Store::close_session(const std::string& token) const {
    if (hex_token(token, 64)) db_.execute("DELETE FROM sessions WHERE token_hash = $1", sha256(token));
}

std::optional<Pilot> Store::session(const std::string& token, bool device) const {
    if (!hex_token(token, 64)) return std::nullopt;
    const auto query = device ?
        "SELECT p.id, p.name FROM devices s JOIN pilots p ON p.id=s.pilot_id WHERE s.token_hash=$1 AND s.expires_at>now()" :
        "SELECT p.id, p.name FROM sessions s JOIN pilots p ON p.id=s.pilot_id WHERE s.token_hash=$1 AND s.expires_at>now()";
    return first(db_.fetch_all(pilots_, query, 1, sha256(token)));
}

void Store::rename(const Pilot& user, const std::string& name) const {
    db_.execute("UPDATE pilots SET name = $1 WHERE id = $2", name, user.id);
}

std::string Store::pair_device(const Pilot& user) const {
    const auto token = random_token();
    db_.execute("DELETE FROM devices WHERE expires_at <= now()");
    db_.execute("INSERT INTO devices(token_hash, pilot_id) VALUES ($1,$2)", sha256(token), user.id);
    return token;
}

void Store::forget_devices(const Pilot& user) const {
    db_.execute("DELETE FROM devices WHERE pilot_id = $1", user.id);
}

std::vector<Circuit> Store::circuits(const std::string& term) const {
    return db_.fetch_all(circuits_, list_circuits, 60, term);
}

std::vector<Lap> Store::recent() const { return db_.fetch_all(laps_, recent_laps, 20); }

std::vector<Lap> Store::board(const std::string& circuit) const {
    return db_.fetch_all(laps_, select_board, 100, circuit);
}

fury::Bytes Store::wire_board(const std::string& circuit) const {
    return db_.fetch_page(laps_, select_board, 100, circuit);
}

std::optional<Circuit> Store::add_circuit(Circuit input) const {
    input.id = random_id();
    return first(db_.fetch_all(circuits_, R"SQL(
        INSERT INTO circuits(id, track, track_id, layout, car, revision) VALUES ($1,$2,$3,$4,$5,$6)
        ON CONFLICT (track_id, layout, car, revision) DO NOTHING
        RETURNING id, track, track_id, layout, car, revision
    )SQL", 1, input.id, input.track, input.track_id, input.layout, input.car, input.revision));
}

bool Store::has_circuit(const std::string& id) const {
    return !db_.fetch_all(keys_, "SELECT id FROM circuits WHERE id=$1", 1, id).empty();
}

std::optional<Circuit> Store::circuit(const std::string& id) const {
    return first(db_.fetch_all(circuits_, "SELECT id, track, track_id, layout, car, revision FROM circuits WHERE id=$1", 1, id));
}

Submission Store::add_lap(
    const Key& lap, const Pilot& user, const std::string& circuit,
    const StoredGhost& ghost, std::int64_t lap_ms
) const {
    return db_.fetch_one(submissions_, "SELECT id, outcome FROM append_hotlap($1,$2,$3,$4,$5,$6,$7)",
        lap.id, circuit, user.id, lap_ms, ghost.digest, ghost.extension, ghost.size);
}

std::optional<StoredGhost> Store::ghost(const std::string& id) const {
    return first(db_.fetch_all(ghosts_, "SELECT digest, extension, size FROM laps WHERE id=$1", 1, id));
}

bool Store::references(const std::string& digest) const {
    return !db_.fetch_all(keys_, "SELECT id FROM laps WHERE digest=$1 LIMIT 1", 1, digest).empty();
}
}
