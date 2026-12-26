# fury-postgres

The Rust PostgreSQL adapter owns the pool, SQL parameter binding and row projection. It calls the frame writer in `fury-core`. When migrating to `fury-core` 0.2, remove the core `db` feature, add `fury-postgres`, and import `fury_postgres::{DatabasePool, QueryExecutor, SqlValue}`. An exhaustive match on `SqlValue` now handles `TypedNull`. Handle errors from direct SQLx calls in your database layer. The Python PostgreSQL build exports `FuryDB` and `SqlNull`.

Use bound values and unique SQL aliases matching the model fields. Apply `ORDER BY` and `LIMIT` in the query and set the page row limit as well. The page limit caps client output. Configure a database statement timeout if server work needs a deadline. Use `DatabasePool::from_pool` to reuse an application-configured SQLx pool.

## Pool limits and shutdown

```rust
use fury_core::{error::Result, schema::registry::SchemaRegistry};
use fury_postgres::{DatabasePool, QueryExecutor};

async fn probe(url: &str) -> Result<u64> {
    let pool = DatabasePool::connect_timed(url, 4, 2_000, 5_000).await?;
    let db = QueryExecutor::new(pool.clone(), SchemaRegistry::default());
    let result = db.execute_affected("SELECT 1", vec![]).await;
    pool.close().await;
    result
}
```

The three required integers are pool size, acquisition milliseconds and statement milliseconds. Each accepts 1 through 2,147,483,647 inclusive. Size the pool for available memory and server capacity. SQLx allocates its idle queue for the configured capacity. Existing `connect` and `connect_with_limit` retain the driver and server policies.

SQLx bounds the wait for a connection, including opening a new session. PostgreSQL enforces `statement_timeout` per statement. These limits are independent. Network delays, client-side decoding and shutdown can extend total elapsed time. The application owns SQL and must preserve session settings. Timed connections reject conflicting `statement_timeout` settings in the URL or `PGOPTIONS`. The pool checks the effective value in milliseconds on every new session before leasing it.

Invalid timed configuration returns `FuryError::Encoding` before opening a connection. Acquisition, server and closed-pool errors return `FuryError::Database`. PostgreSQL reports statement cancellation with SQLSTATE 57014. FuRy never repeats an application statement automatically. A cancelled client wait leaves the outcome of a write uncertain. SQLx may discard a connection with an outstanding error and open a replacement on the next acquisition.

Await `close` to stop new acquisitions and drain outstanding leases across all clones. Release leases before waiting for shutdown. Repeated close calls are safe. See the [live timings and tested versions](../docs/readiness/evidence/3A.md).

## Query results

Each operation submits one application statement. FuRy validates the nonempty scalar model and requested bounds before dispatch. It maps selected names to column positions on the first row and reuses the positions for the rest of the stream. Extra columns are ignored, including repeated aliases outside the model. Duplicate selected aliases return `FuryError::Encoding`. Missing columns, incompatible types and SQL NULL in a required field return `FuryError::TypeMismatch`. Even nullable fields require a compatible SQL type for NULL.

An empty result gives an empty collection or zero bytes. It provides no evidence about the projection. Exercise every query with both zero and nonzero matches. `fetch_record` requires exactly one row and reports the actual count in `QueryResultRowMismatch`. Native clients stop at the second row. `execute_affected` returns the driver's affected count. A failed operation publishes no partial result. SQL side effects may already have occurred.

`fetch_records` and `fetch_page` preserve database order. Use `ORDER BY` for deterministic results. The requested limit must be 0 through 100,000. Zero permits only an empty result. `fetch_records(None)` uses 100,000 before applying the width cap. A page holds at most 100,000 fields across all rows and 16 MiB including framing. A model with four fields therefore admits at most 25,000 rows. Limit violations return `Encoding`. `execute_raw` collects unbounded driver rows outside the high-level profile. [Boundary tests and tested versions](../docs/readiness/evidence/3B.md)

## SQL parameters

Bind up to 65,535 parameters. The adapter uses `int2` for i8, u8 and i16, `int4` for u16 and i32, and `int8` for u32, i64 and u64. The largest SQL u64 is 9,223,372,036,854,775,807. Floats use `float4` and `float8`. Other scalar bindings use `text`, `bytea`, `bool`, `uuid`, `date` and `timestamp without time zone`. Cast zoned timestamps explicitly. Collections and objects are unsupported. For results, integer narrowing checks the range. Int32 accepts int2, Int64 accepts int4, UInt32 accepts nonnegative int4 and Float64 accepts float4 in addition to their usual SQL types.

For a typed SQL null use `SqlValue::TypedNull` with the corresponding FuRy `FieldType`. Legacy `SqlValue::Null` binds an int4 NULL. The adapter adds a comment using the bound type IDs to separate SQLx cache entries for different parameter types. Values stay in the bind arguments.

```sh
bash scripts/test-postgres-local.sh rust
bash scripts/test-postgres-tls-local.sh
cargo bench --locked -p fury-postgres --bench query_page
```

Set `FURY_TEST_DATABASE_URL` to include a disposable PostgreSQL server in the benchmark. Without that variable the same serialization strategies exercise an in-memory source. The [benchmark guide](../benches/README.md) describes the measured paths.

The [tested lock](../docs/readiness/evidence/2A.md) pairs sqlx-core and sqlx-postgres 0.9.0. The async graph resolves pin-project-lite 0.2.19. The JSON comparison uses serde_json 1.0.157 as a development dependency. The live tests covered PostgreSQL 17.12 and temporary local clusters on 15.17.

## Native clients

ABI 1 adds `fury_pg_connect_timed(url, max_connections, acquire_ms, statement_ms, &db)`. Use a writable output slot holding no live handle. Failure clears it and returns `FURY_INVALID_ARGUMENT` for invalid configuration or `FURY_DATABASE_ERROR` for connection failures. After all calls have returned, pass the handle exactly once to `fury_pg_free`. It drains the pool before dropping the runtime. C++ owns this handle through RAII. Go serializes shutdown with concurrent readers.

Build `cargo build --locked --release -p fury-postgres-ffi` from the workspace. Its native SDK distribution consists of the shared library and C headers. The library is composed in [ffi/](ffi), where the PostgreSQL functions and the common codec are linked together. Link it as the sole FuRy library in an application that uses those functions. The base ABI has no database dependency.

Go selects that library with `-tags postgres`. C++ uses `<fury/postgres.hpp>` with the adapter include path `fury-postgres/ffi/include`. Rebuild the clients with the matching library to load the additive `fury_pg_fetch_rows` symbol. Run `bash scripts/test-postgres-local.sh native` for live C ABI, Go and C++ examples.
