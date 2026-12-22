#include <fury/codec.hpp>
#include <cassert>
#include <limits>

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
