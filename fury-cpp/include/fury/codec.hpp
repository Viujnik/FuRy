#pragma once

#include <fury/abi.h>
#include <array>
#include <bit>
#include <cstdint>
#include <memory>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <utility>
#include <vector>

namespace fury {

using Bytes = std::vector<std::uint8_t>;
struct Date { std::int32_t days; };
struct Timestamp { std::int64_t microseconds; };
using Uuid = std::array<std::uint8_t, 16>;

template<class Row, class Value>
struct Field {
    std::string_view name;
    Value Row::*member;
};

template<class Row, class Value>
constexpr auto field(std::string_view name, Value Row::*member) {
    return Field<Row, Value>{name, member};
}

#define FURY_FIELD(Row, Member) ::fury::field(#Member, &Row::Member)
#define FURY_MODEL(Row, ...) \
    static constexpr std::string_view fury_name = #Row; \
    static constexpr auto fury_fields = std::tuple{__VA_ARGS__}

class Error : public std::runtime_error {
public:
    FuryStatus status;
    Error(FuryStatus code, std::string_view operation)
        : std::runtime_error(std::string(operation) + " failed with FuRy status " + std::to_string(code)),
          status(code) {}
};

namespace detail {

inline void check(FuryStatus code, std::string_view operation) {
    if (code != FURY_OK) throw Error(code, operation);
}

inline FurySlice view(std::string_view text) {
    return {reinterpret_cast<const std::uint8_t*>(text.data()), text.size()};
}

template<class T>
struct Optional { using type = T; static constexpr bool enabled = false; };
template<class T>
struct Optional<std::optional<T>> { using type = T; static constexpr bool enabled = true; };

template<class T>
constexpr std::uint32_t kind() {
    using Value = typename Optional<T>::type;
    if constexpr (std::is_same_v<Value, std::string>) return FURY_STRING;
    else if constexpr (std::is_same_v<Value, Bytes>) return FURY_BYTES;
    else if constexpr (std::is_same_v<Value, Date>) return FURY_DATE;
    else if constexpr (std::is_same_v<Value, Timestamp>) return FURY_TIMESTAMP;
    else if constexpr (std::is_same_v<Value, Uuid>) return FURY_UUID;
    else if constexpr (std::is_same_v<Value, bool>) return FURY_BOOL;
    else if constexpr (std::is_same_v<Value, float>) return FURY_F32;
    else if constexpr (std::is_same_v<Value, double>) return FURY_F64;
    else if constexpr (std::is_integral_v<Value> && sizeof(Value) <= 8 &&
                       std::has_single_bit(sizeof(Value))) {
        constexpr std::array<std::uint32_t, 4> signed_kinds{FURY_I8, FURY_I16, FURY_I32, FURY_I64};
        constexpr std::array<std::uint32_t, 4> unsigned_kinds{FURY_U8, FURY_U16, FURY_U32, FURY_U64};
        return (std::is_signed_v<Value> ? signed_kinds : unsigned_kinds)[std::countr_zero(sizeof(Value))];
    } else {
        static_assert(sizeof(Value) == 0, "This model member has no scalar FuRy representation");
    }
}

template<class T>
FuryCell encode(const T& value) {
    FuryCell result{};
    result.state = FURY_PRESENT;
    if constexpr (Optional<T>::enabled) {
        if (value) return encode(*value);
        result.state = FURY_NULL;
    } else if constexpr (std::is_same_v<T, std::string>) {
        result.bytes = view(value);
    } else if constexpr (std::is_same_v<T, Bytes>) {
        result.bytes = {value.data(), value.size()};
    } else if constexpr (std::is_same_v<T, Uuid>) {
        for (std::size_t i = 0; i < value.size(); ++i)
            result.bits[i / 8] |= std::uint64_t(value[i]) << (8 * (i % 8));
    } else if constexpr (std::is_same_v<T, Date>) {
        result.bits[0] = static_cast<std::uint64_t>(value.days);
    } else if constexpr (std::is_same_v<T, Timestamp>) {
        result.bits[0] = static_cast<std::uint64_t>(value.microseconds);
    } else if constexpr (std::is_same_v<T, float>) {
        result.bits[0] = std::bit_cast<std::uint32_t>(value);
    } else if constexpr (std::is_same_v<T, double>) {
        result.bits[0] = std::bit_cast<std::uint64_t>(value);
    } else {
        result.bits[0] = static_cast<std::uint64_t>(value);
    }
    return result;
}

template<class T>
T decode(const FuryDecodedCell& cell, FurySlice input) {
    if constexpr (Optional<T>::enabled) {
        if (cell.state != FURY_PRESENT) return std::nullopt;
        return T{decode<typename Optional<T>::type>(cell, input)};
    } else {
        if (cell.state != FURY_PRESENT) throw Error(FURY_INVALID_FRAME, "required field");
        if constexpr (std::is_same_v<T, std::string> || std::is_same_v<T, Bytes>) {
            if (cell.offset > input.len || cell.len > input.len - cell.offset)
                throw Error(FURY_INVALID_FRAME, "field bounds");
            if (cell.len == 0) return {};
            const auto* first = input.data + cell.offset;
            if constexpr (std::is_same_v<T, std::string>)
                return std::string(reinterpret_cast<const char*>(first), cell.len);
            else
                return Bytes(first, first + cell.len);
        } else if constexpr (std::is_same_v<T, Uuid>) {
            Uuid result{};
            for (std::size_t i = 0; i < result.size(); ++i)
                result[i] = static_cast<std::uint8_t>(cell.bits[i / 8] >> (8 * (i % 8)));
            return result;
        } else if constexpr (std::is_same_v<T, Date>) {
            return Date{static_cast<std::int32_t>(std::bit_cast<std::int64_t>(cell.bits[0]))};
        } else if constexpr (std::is_same_v<T, Timestamp>) {
            return Timestamp{std::bit_cast<std::int64_t>(cell.bits[0])};
        } else if constexpr (std::is_same_v<T, float>) {
            return std::bit_cast<float>(static_cast<std::uint32_t>(cell.bits[0]));
        } else if constexpr (std::is_same_v<T, double>) {
            return std::bit_cast<double>(cell.bits[0]);
        } else if constexpr (std::is_signed_v<T>) {
            return static_cast<T>(std::bit_cast<std::int64_t>(cell.bits[0]));
        } else {
            return static_cast<T>(cell.bits[0]);
        }
    }
}

struct Buffer {
    FuryBuffer value{};
    Buffer() = default;
    Buffer(const Buffer&) = delete;
    ~Buffer() { fury_buffer_free(value); }
    Bytes copy() const {
        return value.len ? Bytes(value.data, value.data + value.len) : Bytes{};
    }
};

} // namespace detail

template<class Row>
class Codec {
    friend class Postgres;
    static constexpr std::size_t columns = std::tuple_size_v<decltype(Row::fury_fields)>;
    static_assert(columns > 0 && columns <= 4096, "FuRy models require one to 4096 fields");
    std::unique_ptr<FurySchema, decltype(&fury_schema_free)> schema_{nullptr, fury_schema_free};

    template<class Value>
    static FuryField describe(Field<Row, Value> field) {
        return {detail::view(field.name), detail::kind<Value>(), detail::Optional<Value>::enabled};
    }

public:
    Codec() {
        if (fury_abi_version() != 1) throw Error(FURY_INVALID_ARGUMENT, "ABI version");
        const auto fields = std::apply([](auto... field) {
            return std::array{describe(field)...};
        }, Row::fury_fields);
        FurySchema* schema = nullptr;
        detail::check(fury_schema_new(detail::view(Row::fury_name), fields.data(), fields.size(), &schema),
                      "compile model");
        schema_.reset(schema);
    }

    // Borrowed handle for native adapters. Keep this codec alive during the call.
    const FurySchema* native_schema() const noexcept { return schema_.get(); }

    Bytes encode(const Row& row) const {
        return encode_page(std::span(&row, 1));
    }

    Row decode(std::span<const std::uint8_t> input) const {
        auto rows = decode_page(input, 1);
        if (rows.empty()) throw Error(FURY_INVALID_FRAME, "empty record");
        return std::move(rows.front());
    }

    Bytes encode_page(std::span<const Row> rows) const {
        if (rows.size() > 100'000 / columns) throw Error(FURY_INVALID_ARGUMENT, "page limit");
        std::vector<FuryCell> cells;
        cells.reserve(rows.size() * columns);
        for (const auto& row : rows) {
            std::apply([&](auto... field) {
                (cells.push_back(detail::encode(row.*(field.member))), ...);
            }, Row::fury_fields);
        }
        detail::Buffer result;
        detail::check(fury_encode_page(schema_.get(), cells.data(), cells.size(), rows.size(), &result.value),
                      "encode page");
        return result.copy();
    }

    std::vector<Row> decode_page(std::span<const std::uint8_t> input, std::size_t max_rows) const {
        FuryPage* page = nullptr;
        detail::check(fury_decode_page(schema_.get(), {input.data(), input.size()}, max_rows, &page),
                      "decode page");
        return materialize_page(page);
    }

private:
    // Take ownership of the page and finish all host copies before releasing it.
    static std::vector<Row> materialize_page(FuryPage* page) {
        std::unique_ptr<FuryPage, decltype(&fury_page_free)> owner(page, fury_page_free);
        FuryPageView view{};
        detail::check(fury_page_view(page, &view), "view page");
        std::vector<Row> result(view.rows);
        std::size_t i = 0;
        for (auto& row : result) {
            std::apply([&](auto... field) {
                ((row.*(field.member) = detail::decode<std::remove_reference_t<decltype(row.*(field.member))>>(
                    view.cells[i++], view.input)), ...);
            }, Row::fury_fields);
        }
        return result;
    }
};

} // namespace fury
