# FuRy benchmarks

Start with the work your application actually does. For example, a screen showing fifty orders may favor a small response. An export that turns thousands of rows into JavaScript objects may spend more time decoding. The [order-feed example](../examples/python/postgresql/quick-quiz/README.md#order-feed-workload) compares both sizes with PostgreSQL, HTTP, and the same fields returned by each codec. It reports gzip sizes separately from the load test.

## HTTP and peak memory

Local comparison on an Apple M4 Pro with CPython 3.14.0, Node 20.19.5 and PostgreSQL 15.17. The short workload reads 50 leaderboard entries. The larger workload reads 1,500 rows from an indexed order and customer join. Each format has 60 timed requests after warmup. Materialization validates identical ordered values. Peak memory uses 120 operations per independent process and includes runtime and library memory.

| Codec | Quiz HTTP p95, ms | Orders HTTP p95, ms | Orders decode p50, ms | Orders raw, bytes | Orders gzip, bytes | Python peak, MiB | Node peak, MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| FuRy v3 | 0.763 | 10.449 | 4.584 | 310,080 | 34,510 | 119.7 | 131.6 |
| JSON direct | 0.786 | 9.368 | 1.496 | 360,151 | 31,017 | 120.1 | 119.6 |
| Protobuf | 0.891 | 10.582 | 2.963 | 128,053 | 30,574 | 119.1 | 131.8 |
| Apache Fory | 0.824 | 14.644 | 0.754 | 118,284 | 27,658 | 120.4 | 131.2 |
| FlatBuffers | 1.125 | 28.064 | 1.546 | 155,632 | 51,470 | 119.5 | 132.4 |
| MessagePack | 0.854 | 8.136 | 1.632 | 285,051 | 31,954 | 117.8 | 131.2 |
| CBOR | 0.815 | 8.465 | 1.790 | 285,200 | 31,913 | 120.0 | 131.7 |
| Avro | 0.862 | 10.689 | 0.796 | 116,769 | 27,941 | 118.3 | 130.9 |
| Arrow IPC | 1.423 | 10.500 | 1.693 | 183,776 | 37,020 | 121.9 | 131.9 |

On the order feed, eight concurrent clients ran for three seconds per route. FuRy reached 149 requests/s, JSON direct 225, FlatBuffers 47, MessagePack 274, CBOR 294 and Arrow IPC 297. The run completed 6,232 requests with zero errors across all measured routes. Each client fully decodes and checks its responses on the same host as the server.

FuRy had the lowest observed HTTP p95 on the small page. For orders, FuRy's p95 was 28% above MessagePack and the full decode took about three times as long as FlatBuffers. The v3 frames carry names in every row. The workload measures all fields, including the work of turning them into ordinary JavaScript objects. The FlatBuffers Python builder, the Rust SQLx path and the other driver paths perform different work on the server.

```sh
export QUIZ_COMPARE_CODECS=1 QUIZ_BENCH_ITERATIONS=60
QUIZ_DATASET=quiz QUIZ_PAGE_SIZE=50 bash examples/python/postgresql/quick-quiz/run.sh bench
QUIZ_DATASET=orders QUIZ_PAGE_SIZE=1500 bash examples/python/postgresql/quick-quiz/run.sh bench
QUIZ_DATASET=orders QUIZ_PAGE_SIZE=1500 QUIZ_BENCH_ITERATIONS=120 \
  bash examples/python/postgresql/quick-quiz/run.sh memory
QUIZ_DATASET=orders QUIZ_PAGE_SIZE=1500 QUIZ_CLIENTS=8 QUIZ_LOAD_SECONDS=3 \
  bash examples/python/postgresql/quick-quiz/run.sh load
```

Use the [example setup](../examples/python/postgresql/quick-quiz/README.md#verify-and-compare) for dependencies. The HTTP paths use the uncompressed body. Gzip sizes come from the representative response after the timed run.

The scalar reader now validates and decodes fixed-width fields in one core pass. WASM and the native C ABI reuse it. A same-process comparison of two WASM builds used 140 samples on the 1,500-row fixture. Cached-body decode p50 moved from 4.570 to 4.397 ms. HTTP p95 in that comparison was 9.826 ms with the baseline and 11.017 ms with the candidate. Wire size was unchanged.

## Hotlap Grid

The [C++ example](../examples/hotlap-grid/README.md) has a separate loopback benchmark. PostgreSQL holds 10,000 attempts. The board projects its top 100 rows. The timed client reads the HTTP headers and consumes the entire body. It samples 160 warmed requests for each route.

| Route | Body, bytes | HTTP p50, ms | HTTP p95, ms |
| --- | ---: | ---: | ---: |
| HTML | 7,447 | 0.065 | 0.079 |
| Recent attempts and track directory | 4,503 | 0.237 | 0.256 |
| Board in JSON | 21,666 | 0.457 | 0.487 |
| Board in FuRy | 19,465 | 0.285 | 0.316 |

Eight clients read the FuRy board at approximately 9,451 requests/s with p95 0.406 ms. The C++ process RSS after the run was 12,784 KiB. PostgreSQL was a separate process. HTML, CSS and JavaScript total 9,098 bytes using offline gzip level 6. The WebP asset is 34,076 bytes. The browser has separate parse, style and rendering costs. These timings describe loopback on the Apple M4 Pro.

In a 512-file idle directory, the companion's highest sampled RSS was 6,224 KiB without its local UI and 6,480 KiB with it. Median sampled CPU was 0.45% and 0.65% respectively. The watcher reads metadata every 750 ms and opens the file contents when the user publishes. The process samples cover short local runs.

```sh
bash examples/hotlap-grid/run.sh bench
```

## BSON-to-page encoding

The [MongoDB lap example](../examples/rust/mongodb/laps) starts with the same in-memory BSON documents. It validates ordered values and exact 64-bit IDs, warms each encoder for 50 passes, and times 300 passes. The BSON variant writes an enclosing document with a `rows` array. FlatBuffers writes an equivalent typed vector. The duration excludes a database cursor, HTTP and decoding. The table records the earlier three-format run.

| Rows | FuRy p50, µs | JSON p50, µs | BSON p50, µs | FuRy bytes | JSON bytes | BSON bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 10.9 | 6.7 | 6.5 | 3,546 | 4,231 | 3,917 |
| 1,500 | 149.6 | 94.2 | 93.7 | 110,152 | 130,653 | 123,058 |

Use the [driver integration test](../fury-mongodb/tests/contract.rs) for equivalent data from a live cursor. The [ClickHouse test](../fury-clickhouse/tests/contract.rs) checks the typed cursor and rejection cases.

## Frontend page

The formats use the same ordered fixture. The timed work depends on the scenario and format.

| Scenario | Timed work per batch |
| --- | --- |
| Open | Decode the JSON or MessagePack page, or open and dispose a WASM record per row |
| Open and read three fields | Open the page and read `id`, `username`, and `is_active` from every row |
| Update and serialize | Open the page, edit `username` in every row, then emit the complete page |

FlatBuffers measures opening a trusted view, reading three fields per row, making owned JavaScript rows, and rebuilding after a change. The JavaScript runtime used here has no verification pass. Keep those timings distinct from readers which validate every known field while opening. The Rust benchmark uses FlatBuffers' checked root reader for its validated access comparison.

Each variant starts in a fresh Node process. Timings include UTF-8 conversion for JSON, explicit `free()` for WASM, and batch assembly for round-trips. File reads, fixture hashes, splitting input FuRy frames, WASM initialization, warmup, and forced GC are outside the timed interval. A setup check verifies field values and their order. For round-trips it also checks every unedited field. PostgreSQL fixture generation compares every projected field returned by SQLx and asyncpg before publishing the triplet. JavaScript test values and checksums fit its safe integer range.

Each JSON sample records the corpus hash, format payload size, runtime WASM hash, p50/p95 latency, raw samples, and end-of-run RSS for the whole Node process. Read latency and RSS together with the workload scope. Throughput, per-operation allocations, cold initialization and browser rendering require separate measurements.

## Run the frontend checks

Build the Python and Node-target WASM packages with `FURY_WASM_PROFILE=release bash scripts/check-bindings.sh`. Run from the repository root.

```sh
npm ci --prefix fury-ts/benches/page --ignore-scripts --no-audit --no-fund
node --test fury-ts/tests/benchmark.test.mjs
export FURY_BENCH_PYTHON="$PWD/target/bindings/current/venv/bin/python"
export FURY_BENCH_WASM="$PWD/target/bindings/current/wasm/fury_ts.js"
node --expose-gc fury-ts/benches/page/check.mjs --smoke
results=$(mktemp -d)
node --expose-gc fury-ts/benches/page/check.mjs --out "$results"
echo "$results"
```

Set `FURY_WASM_PROFILE=release` before building for latency measurements. Use one runner, matching Rust, Node and WASM build flags, and an otherwise idle machine for both versions.

```sh
node --expose-gc fury-ts/benches/page/check.mjs \
  --baseline-wasm /path/to/baseline/fury_ts.js \
  --out /path/to/empty/paired-results
```

The experiment alternates baseline and candidate order across eight independent pairs. For generated fixtures, each runtime encodes the same ordered rows with its native writer. The harness matches the JSON, MessagePack and registry hashes and reports each wire size. With an explicit fixture directory both readers consume the supplied bytes. The comparison uses process medians and a one-sided paired sign test. Each scenario uses the median absolute deviation of its baseline log latencies as the noise margin. The significance threshold is corrected for the number of scenarios. The command returns nonzero on a flagged scenario and preserves every sample plus `comparison.json`. Increase the number of trials if variation makes the result inconclusive. A base without a WASM codec has no matching performance comparison.

## PostgreSQL and Rust

Install `fury-py/benches/postgresql/requirements.txt` in a Python environment with FuRy. Run `make node` from `benches` for timings on a seeded PostgreSQL page or `make` for all suites and a report in `results/latest`. The seed recreates `users` in the disposable benchmark database. To reuse a fixture without querying PostgreSQL again, run the Node checker with `--fixtures DIRECTORY`. To prepare the PostgreSQL corpus separately:

```sh
cd fury-py/benches/postgresql
FURY_BENCH_ROWS=128 FURY_BENCH_DSN="$DISPOSABLE_DSN" \
  python3 -m run --emit-fixtures --fixture-dir /path/to/fixture
```

Python latency includes query execution and driver work. The `fury_fetch_page` variant returns the complete page. The older `fury_to_bytes` variant encodes Python models and sums the resulting lengths. The asyncpg variants materialize driver rows and encode them with JSON, MessagePack, or FlatBuffers. Criterion's Rust microbenchmarks include native codec work and an 8 KiB byte field. JSON represents the binary field as base64. MessagePack and FlatBuffers store it natively.

The compact JSON case `asyncpg_to_json_msgspec` uses msgspec 0.23.0. The runner records the installed version in the result and fixture metadata. Use a fresh timestamp. The runner refuses to reuse a directory containing `env.json`. Keep historical `asyncpg_to_json_orjson` results under their original names.

The [2A comparison](../docs/readiness/evidence/2A.md) explains the security-driven replacement and reports its cost. On the default 1,000-row corpus both serializers produced 7,260,753 identical bytes. CI checks the original SHA-256 after seeding a disposable database. Custom row counts or data require their own reference digest.

## Crate benchmarks

```sh
cargo bench --locked -p fury-core --bench core
cargo bench --locked -p fury-ffi --bench native
cargo bench --locked -p fury-postgres --bench query_page
```

The native benchmark first verifies equal output from Rust and the exported ABI. It measures Rust entry points, including result ownership. The Go examples exercise the extra cgo boundary separately. The PostgreSQL benchmark crosses source with format using the same typed rows, and reports the direct streaming path separately. Set `FURY_TEST_DATABASE_URL` for PostgreSQL measurements. A local timing result applies to its stated workload and does not measure HTTP throughput.

Run `cargo bench --locked -p fury-ffi --bench native -- native_page_ownership` to compare the previous two-copy native path with transferring the owned Rust page. Both variants check and decode the same prepared bytes. This isolates page ownership before Go or C++ materialization and excludes SQL.

### Local Rust measurements

Criterion estimates from 12 samples per scenario on an Apple M4 Pro running Rust 1.94.1 and local PostgreSQL 15.17. The workload has an exact 64-bit ID and a short name per row.

| Workload | FuRy, typed rows | JSON, typed rows | FuRy, direct PostgreSQL stream |
| --- | ---: | ---: | ---: |
| Memory, 250 rows | 22.49 µs | 19.37 µs | |
| PostgreSQL, 250 rows | 226.54 µs | 222.01 µs | 219.28 µs |
| PostgreSQL, 1,500 rows | 895.01 µs | 880.50 µs | 872.83 µs |

Preparing column ordinals on the first row and borrowing text and bytes in the writer brought the 1,500-row streaming path from 995.58 to 872.83 µs across the development runs. The paired WASM benchmark found no flagged regression against the branch base in its three measured scenarios.

## Python boundary

The [native ABI benchmark](../fury-py/benches/postgresql/native_abi.py) compares a sequential PostgreSQL workload through PyO3, a blocking `ctypes` call and that same call via `asyncio.to_thread`. All three use the same Rust adapter, two connections per pool, and the same result as Python `bytes`. The benchmark checks byte equality and rotates execution order.

| Rows | PyO3 async, µs | C ABI blocking, µs | C ABI via `to_thread`, µs |
| ---: | ---: | ---: | ---: |
| 1 | 112.94 | 75.75 | 136.08 |
| 50 | 149.29 | 112.98 | 172.27 |
| 250 | 281.50 | 246.44 | 309.40 |
| 1,500 | 959.94 | 962.90 | 1,046.17 |

These are the median p50 estimates of three runs with 300 timed calls per path and size. The host was an Apple M4 Pro with CPython 3.14.0, Rust 1.94.1 and PostgreSQL 15.17 on a local socket. In separate processes on the same workload, median peak RSS was 32.48 MiB for PyO3, 31.00 MiB for blocking C ABI and 31.25 MiB for C ABI via `to_thread`. RSS includes Python, the loaded library and their runtimes. Application throughput depends on request concurrency and the deployed workload.

Build the Python bindings with `FURY_PY_POSTGRES=1 FURY_PYTHON=python3.14 bash scripts/check-bindings.sh`. Set `FURY_TEST_DATABASE_URL` to a disposable PostgreSQL instance and run from the repository root on macOS. On Linux, use `libfury_postgres_ffi.so`.

```sh
CARGO_PROFILE_RELEASE_STRIP=none cargo build --locked --release -p fury-postgres-ffi
repo=$PWD
scratch=$(mktemp -d)
(
  cd "$scratch"
  "$repo/target/bindings/current/venv/bin/python" -I \
    "$repo/fury-py/benches/postgresql/native_abi.py" "$repo/target/release/libfury_postgres_ffi.dylib"
)
```

On macOS, run one variant per process under `/usr/bin/time -l` with `--only pyo3`, `--only native` or `--only threaded` to compare peak RSS.
