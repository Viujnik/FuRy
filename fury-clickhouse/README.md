# FuRy for ClickHouse

Pass a bound ClickHouse `Query` and a FuRy model schema to `fetch_page`. The client opens a typed RowBinary cursor and validates column types by default. The projection closure borrows text and bytes from each row while the shared writer appends it to a complete page. Use `encode_rows` for data you already have in memory.

This experimental Rust adapter preserves cursor order. Use an explicit `ORDER BY` with a tie breaker and a server-side `LIMIT`. The adapter reads the supplied query and rejects excess rows locally. A zero row bound accepts only an empty result. The effective count is capped by the collection limit and the total-value budget divided by model width. The default page budget is 100,000 scalar values and 16 MiB including headers.

Match the driver's exact column types, including text nullability. A driver or cursor failure returns `Error::Driver`. A projection or page failure returns `Error::Wire`. The projection's borrow ends before the next cursor read. A failure drops the unfinished page and cursor without publishing bytes. Configure credentials, compression and server execution time on the driver. Use a client deadline for the entire wait. Cursor drop gives no guarantee of immediate server cancellation. Writes and mutations use the driver's native API.

The pinned Rust driver understands LZ4 for compressed responses. Servers that default to ZSTD require an explicit choice on the client.

The [tested graph](../docs/readiness/evidence/2A.md) uses driver 0.14.2 with pin-project-lite 0.2.19 in the async dependencies. The [3C tests](../docs/readiness/evidence/3C.md) compared live ClickHouse 26.8.76.5 results with individual core records, including ordered ties, nullable text and a successful query after a late failure.

```rust
use clickhouse::{Client, Compression};

let client = Client::default()
    .with_url(url)
    .with_compression(Compression::Lz4)
    .with_option("network_compression_method", "LZ4");
```

For an uncompressed connection, use `with_compression(Compression::None)`. Both settings keep column validation enabled. The adapter uses the transport selected by the supplied query.

```sh
cargo test --locked -p fury-clickhouse
FURY_TEST_CLICKHOUSE_URL=http://127.0.0.1:8123 \
  cargo test --locked -p fury-clickhouse --test contract -- --ignored
```

The live test needs a disposable server and accepts `FURY_TEST_CLICKHOUSE_USER` and `FURY_TEST_CLICKHOUSE_PASSWORD` if it requires authentication. See the [typed projection](tests/contract.rs). The FuRy adapter is exposed from Rust.
