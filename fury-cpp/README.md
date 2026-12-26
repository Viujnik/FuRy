# FuRy for C++

Declare a C++20 struct and list its members once in `FURY_MODEL`. A `fury::Codec` compiles the model and owns its native schema.

```cpp
#include <fury/codec.hpp>

struct User {
    std::int64_t id;
    std::string display_name;
    FURY_MODEL(User, FURY_FIELD(User, id), FURY_FIELD(User, display_name));
};

fury::Codec<User> codec;
```

Call `encode` and `decode` for one record, or `encode_page` and `decode_page` for a batch. Use `std::optional<T>` for nullable fields. Returned records and byte vectors own their data. Failed operations throw `fury::Error`.

Use `fury-cpp/include` and `fury-ffi/include` as include paths and link the Rust `fury-ffi` shared library. The examples configure the compiler and linker.

```sh
bash examples/cpp/run.sh memory
bash examples/cpp/run.sh test
bash scripts/test-postgres-local.sh native
```

For PostgreSQL, add `fury-postgres/ffi/include` to the include paths, link `fury_postgres_ffi` as the sole FuRy library, include `<fury/postgres.hpp>`, and use `Postgres` for synchronous `fetch_one`, `fetch_all`, `fetch_page` and `execute`. See the [live example](../examples/cpp/postgresql/records).

Use `auto db = fury::Postgres::connect_timed(url, 4, 2000, 5000);` for four connections, 2 s acquisition and 5 s statement limits. Each integer must be in 1..2147483647. Invalid settings throw `fury::Error` with `FURY_INVALID_ARGUMENT`. Acquisition and statement timeouts throw `fury::Error` with `FURY_DATABASE_ERROR`. Join all callers before destroying or moving the owner. Its destructor releases the native handle once. [Pool contract and tested versions](../docs/readiness/evidence/3A.md)

`fetch_all` and `fetch_one` copy each string and byte field into its owning C++ value while the Rust page view is alive. `fetch_page` returns the full wire bytes in an owning vector. Both paths reject results that exceed their limits.

The `status` on `fury::Error` distinguishes database failures, invalid projections and invalid requests such as exceeding the result limit.

`fetch_one` rejects a second row. `fetch_all` and `fetch_page` accept 0 through 100,000 rows with a shared cap of 100,000 fields and 16 MiB. Zero permits only an empty result. Empty results cannot validate the SQL projection. Missing or incompatible columns including mistyped NULL throw `FURY_INVALID_SCHEMA` on a matching row. Duplicate selected aliases, cardinality and limit violations throw `FURY_INVALID_ARGUMENT`. Errors publish no prefix. Bind an empty `std::optional<T>` for typed NULL. A SQL `std::uint64_t` must fit in `std::int64_t`. [Projection tests and versions](../docs/readiness/evidence/3B.md)

The current API covers scalar records and scalar pages. See the [binding contract](../ARCHITECTURE.md#binding-contract) for the remaining operations.
