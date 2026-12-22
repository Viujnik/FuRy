#pragma once
#include <hotlap/models.hpp>
#include <fury/postgres.hpp>

namespace hotlap {
class Store {
public:
    explicit Store(const std::string& dsn) : db_(dsn, 4) {}
    void start_login(const std::string& state) const;
    bool take_login(const std::string& state) const;
    bool use_nonce(const std::string& nonce) const;
    std::string open_session(const std::string& steam_id) const;
    void close_session(const std::string& token) const;
    std::optional<Pilot> session(const std::string& token, bool device = false) const;
    void rename(const Pilot& user, const std::string& name) const;
    std::string pair_device(const Pilot& user) const;
    void forget_devices(const Pilot& user) const;

    std::vector<Circuit> circuits(const std::string& term) const;
    std::vector<Lap> recent() const;
    std::vector<Lap> board(const std::string& circuit) const;
    fury::Bytes wire_board(const std::string& circuit) const;
    std::optional<Circuit> add_circuit(Circuit circuit) const;
    std::optional<Circuit> circuit(const std::string& id) const;
    bool has_circuit(const std::string& id) const;
    Submission add_lap(const Key& lap, const Pilot& user, const std::string& circuit,
                       const StoredGhost& ghost, std::int64_t lap_ms) const;
    std::optional<StoredGhost> ghost(const std::string& id) const;
    bool references(const std::string& digest) const;

private:
    fury::Postgres db_;
    fury::Codec<Key> keys_;
    fury::Codec<Pilot> pilots_;
    fury::Codec<Circuit> circuits_;
    fury::Codec<Lap> laps_;
    fury::Codec<StoredGhost> ghosts_;
    fury::Codec<Submission> submissions_;
};
}
