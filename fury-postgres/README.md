# fury-postgres

The Rust PostgreSQL adapter owns the pool, SQL parameter binding and row projection. It calls the frame writer in `fury-core`. When migrating to `fury-core` 0.2, remove the core `db` feature, add `fury-postgres`, and import `fury_postgres::{DatabasePool, QueryExecutor, SqlValue}`. An exhaustive match on `SqlValue` now handles `TypedNull`. Handle errors from direct SQLx calls in your database layer. The Python PostgreSQL build exports `FuryDB` and `SqlNull`.

Use bound values and unique SQL aliases matching the model fields. Apply `ORDER BY` and `LIMIT` in the query and set the page row limit as well. The page limit caps client output. Configure a database statement timeout if server work needs a deadline. Use `DatabasePool::from_pool` to reuse an application-configured SQLx pool.

For a nonempty result, `QueryExecutor::row_to_buffer` rejects a repeated alias matching a model field with `FuryError::Encoding` before returning a record. This check also applies to a model restored directly from JSON. Repeated aliases outside the model are ignored. [Projection test and versions](../docs/readiness/evidence/1A.md)

For a typed SQL null use `SqlValue::TypedNull` with the corresponding FuRy `FieldType`. The adapter adds a comment using the bound type IDs to separate SQLx cache entries for different parameter types. Values stay in the bind arguments.

```sh
bash scripts/test-postgres-local.sh rust
bash scripts/test-postgres-tls-local.sh
cargo bench --locked -p fury-postgres --bench query_page
```

Set `FURY_TEST_DATABASE_URL` to include a disposable PostgreSQL server in the benchmark. Without that variable the same serialization strategies exercise an in-memory source. The [benchmark guide](../benches/README.md) describes the measured paths.

The [tested lock](../docs/readiness/evidence/2A.md) pairs sqlx-core and sqlx-postgres 0.9.0. The async graph resolves pin-project-lite 0.2.19. The JSON comparison uses serde_json 1.0.157 as a development dependency. The live tests covered PostgreSQL 17.12 and temporary local clusters on 15.17.

## Native clients

Build `cargo build --locked --release -p fury-postgres-ffi` from the workspace. Its native SDK distribution consists of the shared library and C headers. The library is composed in [ffi/](ffi), where the PostgreSQL functions and the common codec are linked together. Link it as the sole FuRy library in an application that uses those functions. The base ABI has no database dependency.

Go selects that library with `-tags postgres`. C++ uses `<fury/postgres.hpp>` with the adapter include path `fury-postgres/ffi/include`. Rebuild the clients with the matching library to load the additive `fury_pg_fetch_rows` symbol. Run `bash scripts/test-postgres-local.sh native` for live C ABI, Go and C++ examples.
