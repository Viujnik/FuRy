# FuRy for ClickHouse

Pass a bound ClickHouse `Query` and a FuRy model schema to `fetch_page`. The client opens a typed RowBinary cursor and validates column types by default. The projection closure borrows text and bytes from each row while the shared writer appends it to a complete page. Use `encode_rows` for data you already have in memory.

Keep the query ordered and bounded and match its exact types, including the nullability of text columns. A wrong type or oversized result fails the page. Pass connection credentials and compression settings to the official driver. Writes and mutations use the driver's native API.

The pinned Rust driver understands LZ4 for compressed responses. Servers that default to ZSTD require an explicit choice on the client.

The [tested graph](../docs/readiness/evidence/2A.md) uses driver 0.14.2 with pin-project-lite 0.2.19 in the async dependencies. Live cursor tests on ClickHouse 26.8.76.5 compared output bytes with the in-memory writer.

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
