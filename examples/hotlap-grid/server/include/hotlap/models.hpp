#pragma once
#include <fury/codec.hpp>
#include <cstdint>
#include <string>

namespace hotlap {
struct Pilot {
    std::string id, name;
    FURY_MODEL(Pilot, FURY_FIELD(Pilot, id), FURY_FIELD(Pilot, name));
};

struct Circuit {
    std::string id, track, track_id, layout, car, revision;
    FURY_MODEL(Circuit, FURY_FIELD(Circuit, id), FURY_FIELD(Circuit, track), FURY_FIELD(Circuit, track_id),
               FURY_FIELD(Circuit, layout), FURY_FIELD(Circuit, car), FURY_FIELD(Circuit, revision));
};

struct Lap {
    std::string id, circuit_id, pilot, track, layout, car;
    std::int64_t lap_ms, published_ms;
    FURY_MODEL(Lap, FURY_FIELD(Lap, id), FURY_FIELD(Lap, circuit_id), FURY_FIELD(Lap, pilot),
               FURY_FIELD(Lap, track), FURY_FIELD(Lap, layout), FURY_FIELD(Lap, car),
               FURY_FIELD(Lap, lap_ms), FURY_FIELD(Lap, published_ms));
};

struct StoredGhost {
    std::string digest, extension;
    std::int64_t size;
    FURY_MODEL(StoredGhost, FURY_FIELD(StoredGhost, digest),
               FURY_FIELD(StoredGhost, extension), FURY_FIELD(StoredGhost, size));
};

struct Key {
    std::string id;
    FURY_MODEL(Key, FURY_FIELD(Key, id));
};

struct Submission {
    std::string id, outcome;
    FURY_MODEL(Submission, FURY_FIELD(Submission, id), FURY_FIELD(Submission, outcome));
};
}
