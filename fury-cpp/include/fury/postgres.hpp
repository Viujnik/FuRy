#pragma once

#include <fury/codec.hpp>
#include <fury/postgres_abi.h>
#include <utility>

namespace fury {

// A synchronous native connection pool. Each call binds its parameters.
class Postgres {
    std::unique_ptr<FuryPostgres, decltype(&fury_pg_free)> pool_{nullptr, fury_pg_free};

    explicit Postgres(FuryPostgres* pool) : pool_(pool, fury_pg_free) {}

    template<class... Args>
    static auto parameters(const Args&... values) {
        return std::array<FurySqlArg, sizeof...(Args)>{{{detail::kind<Args>(), detail::encode(values)}...}};
    }

public:
    explicit Postgres(std::string_view url, std::uint32_t max_connections = 0) {
        if (fury_abi_version() != 1) throw Error(FURY_INVALID_ARGUMENT, "ABI version");
        FuryPostgres* pool = nullptr;
        detail::check(fury_pg_connect(detail::view(url), max_connections, &pool), "connect");
        pool_.reset(pool);
    }

    static Postgres connect_timed(std::string_view url, std::uint32_t max_connections,
                                  std::uint32_t acquire_ms, std::uint32_t statement_ms) {
        if (fury_abi_version() != 1) throw Error(FURY_INVALID_ARGUMENT, "ABI version");
        FuryPostgres* pool = nullptr;
        detail::check(fury_pg_connect_timed(detail::view(url), max_connections, acquire_ms,
                                           statement_ms, &pool), "connect");
        return Postgres(pool);
    }

    template<class... Args>
    std::uint64_t execute(std::string_view sql, const Args&... values) const {
        const auto args = parameters(values...);
        std::uint64_t affected = 0;
        detail::check(fury_pg_execute(pool_.get(), detail::view(sql), args.data(), args.size(), &affected),
                      "execute");
        return affected;
    }

    template<class Row, class... Args>
    Bytes fetch_page(const Codec<Row>& codec, std::string_view sql, std::size_t max_rows,
                     const Args&... values) const {
        const auto args = parameters(values...);
        detail::Buffer output;
        detail::check(fury_pg_fetch_page(pool_.get(), codec.native_schema(), detail::view(sql),
                                         args.data(), args.size(), max_rows, &output.value), "fetch page");
        return output.copy();
    }

    template<class Row, class... Args>
    std::vector<Row> fetch_all(const Codec<Row>& codec, std::string_view sql, std::size_t max_rows,
                               const Args&... values) const {
        const auto args = parameters(values...);
        FuryPage* page = nullptr;
        detail::check(fury_pg_fetch_rows(pool_.get(), codec.native_schema(), detail::view(sql),
                                         args.data(), args.size(), max_rows, &page), "fetch page");
        return Codec<Row>::materialize_page(page);
    }

    template<class Row, class... Args>
    Row fetch_one(const Codec<Row>& codec, std::string_view sql, const Args&... values) const {
        auto rows = fetch_all(codec, sql, 1, values...);
        if (rows.empty()) throw Error(FURY_INVALID_ARGUMENT, "query requires exactly one row");
        return std::move(rows.front());
    }
};

} // namespace fury
