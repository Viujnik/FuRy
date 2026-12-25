# FuRy architecture

This page describes the implemented system. For the next release use the [target architecture](docs/readiness/TARGET_ARCHITECTURE.md), [compatibility policy](docs/readiness/COMPATIBILITY.md) and [implementation tasks](docs/readiness/README.md).

FuRy has one Rust implementation of schemas and the wire format. A frame is a single encoded record. A page is an ordered sequence of frames. Language bindings call the core and convert values at the language boundary. A database adapter maps driver values into a FuRy schema and streams the result to the core writer.

```mermaid
flowchart LR
    Go["Go consumer"] --> GoSDK["fury-go"]
    CPP["C++ consumer"] --> CPPSDK["fury-cpp"]
    GoSDK --> FFI["fury-ffi"]
    CPPSDK --> FFI
    Python["Python consumer"] --> Py["fury-py"]
    Browser["TypeScript consumer"] --> Wasm["fury-ts"]
    FFI --> Core["fury-core"]
    GoSDK --> PGABI["fury-postgres-ffi"]
    CPPSDK --> PGABI
    PGABI --> PG["fury-postgres"]
    PGABI --> FFI
    Py --> Core
    Py --> PG
    Wasm --> Core
    PG --> Core
    PG --> DB[("PostgreSQL")]
    Mongo["fury-mongodb"] --> Core
    Mongo --> MongoDB[("MongoDB")]
    Click["fury-clickhouse"] --> Core
    Click --> ClickHouse[("ClickHouse")]
```

| Crate | Owns | Checks |
| --- | --- | --- |
| `fury-core` | Schema registry, v2/v3 validation, v3 encoding, record edits, page and value budgets | [Wire contracts](fury-core/tests/wire_contract.rs), [defensive tests](fury-core/tests/security.rs), [codec benchmarks](fury-core/benches/core.rs) |
| `fury-postgres` | Pool, bound arguments, SQL type and alias validation, projection | [Live integration and TLS](fury-postgres/tests), [query and encode benchmark](fury-postgres/benches/query_page.rs) |
| `fury-mongodb` | MongoDB query projection and BSON values | [Contracts and live cursor](fury-mongodb/tests), [BSON dataset example](examples/rust/mongodb/laps) |
| `fury-clickhouse` | ClickHouse RowBinary cursor and typed projections | [Contracts and live cursor](fury-clickhouse/tests) |
| `fury-postgres-ffi` | Native PostgreSQL entry points and composition with the common ABI | [Live contract](fury-postgres/ffi/tests/postgres.rs) |
| `fury-ffi` | Versioned native interface, Rust-owned results, supported scalar conversion | [ABI tests](fury-ffi/tests), [native benchmark](fury-ffi/benches/native.rs) |
| `fury-py` | PyO3 model definitions and Python API | [Python fixtures](fury-py/tests), [PostgreSQL benchmarks](fury-py/benches/postgresql) |
| `fury-go` | Go model inference, cgo calls and typed results | [Model and boundary tests](fury-go/tests), [live PostgreSQL example](examples/go/postgresql/records) |
| `fury-cpp` | C++20 model descriptors, native handle ownership and typed results | [Contract tests](fury-cpp/tests), [live PostgreSQL example](examples/cpp/postgresql/records) |
| `fury-ts` | WASM bindings, exact integers, conversion to JavaScript values | [WASM integration tests](fury-ts/tests), [page benchmark](fury-ts/benches/page) |
| `fury-cli` | Schema extraction and TypeScript generation | [Destination validation and packaged interop](fury-cli/tests) |

Keep source in the language's usual layout, contract and defensive checks in the corresponding `tests/` directory, and benchmark runners in `benches/`. Application workloads live in `examples/<language>/<database>/<project>`. A project crossing languages and databases lives directly under `examples/`.

## Binding contract

A **model** names a set of fields and types. A **codec** translates the native model values to and from a frame. A **frame** holds one record and supports field lookup and edits. A **page** is an ordered, bounded batch of frames. Applications declare models once in native code. Explicit stable schema IDs are optional. New writes use v3 and readers support v2.

Every backend binding targets the shared scalar record, bounded page and enabled database operations. Distinguish ordinary edits to a materialized value from editing an encoded frame with unknown payload retention. Browser TypeScript focuses on generated models, bounded decoding and field access. Versioned exact bundles require explicit stable IDs.

The [stage-0 matrix](SDK_CONTRACT.md#stage-0-capability-baseline) and [baseline](BASELINE.md) preserve earlier observations. The target adds a typed Rust path, keeps frame editing where already exposed and leaves collections outside the shared profile.

| Contract | Python | Go | C++ | Browser TypeScript |
| --- | --- | --- | --- | --- |
| In-memory scalar records | Inherit `BaseModel`, pass keyword values, use `from_bytes` | `New[T]`, `Encode`, `Decode` | `FURY_MODEL`, `Codec<T>` | WASM records and generated types |
| Lists and maps | Typed annotations | Pending | Pending | The CLI rejects these fields in TypeScript generation |
| Edit an encoded frame | `update_field` | Pending | Pending | WASM record API |
| Bounded scalar pages | PostgreSQL to bytes | In-memory and PostgreSQL | In-memory and PostgreSQL | WASM to objects |
| PostgreSQL | `fetch_one`, `fetch_all`, `fetch_page`, `execute` | Same operations via the optional build tag | Same operations via the optional PostgreSQL library | |
| MongoDB and ClickHouse | Pending | Pending | Pending | |

The native backends cover signed and unsigned integer widths, booleans, floats, UTF-8, bytes, civil dates, microsecond timestamps, UUIDs and nullable fields. Nested models still need a schema-resolution contract. Python collects records under the shared page budget and accepts a lower `max_rows` cap. Go and C++ require an explicit row bound on `fetch_all`. The JavaScript projection uses `Date` with millisecond precision. Its page representation supports sparse fields, including older frames with fields absent.

Each database crate owns its driver's query representation, parameter binding and authentication. The shared `PageWriter` enforces field, byte and row budgets for all three adapters. A failed value conversion leaves the writer's previously encoded rows intact. Adapters return a complete page or an error. The MongoDB query limits its cursor to the requested page. A SQL caller specifies `ORDER BY` and `LIMIT` in the query, and the writer rejects an oversized result.

The C ABI is a shared interface for callers that can load a native library. Applications link one native library per process. The PostgreSQL build composes the common codec with the PostgreSQL functions. For typed rows, it moves the owned Rust page into the decoded view. Go and C++ copy strings and bytes as needed to return independent host values. Applications can use their own driver and pass projected rows to the common codec.

Python uses PyO3 to call Rust directly. Enable the `postgres` feature to include the asynchronous database API. The base wheel has the same model codec. A Python caller can also use `ctypes` with the C ABI. The benchmark reports blocking and event-loop-safe calls separately. [Python boundary measurements](benches/README.md#python-boundary)

The database adapters share a projection contract. Each gives the core a schema and provides one value per field via `PageWriter::push`. The concrete PostgreSQL driver has typed conversions for UUID, date and timestamp. Keeping driver-specific parameter, query and transaction APIs at the adapter allows an application to choose its pool or use an unrelated database library. An ORM can use those APIs from a separate package.

## Invariants across boundaries

- Field names, declared types, widths, nullability and ordered rows describe the same values across packages. Use snake_case wire names. Use each binding's native spelling for public symbols and apply an explicit name mapping where needed.
- A frame is valid only when its byte count matches the enclosing length and known fields conform to the declared schema. Readers can retain or skip unknown fields. For editing, an error leaves the previous finished record available.
- Each page is bounded in bytes and rows. Known values have a per-frame decode budget, and page readers count every field entry. No binding should publish a partial page after a failed decode.
- Pass one known allocation owner across a native boundary. Complete borrows before the owner can release or mutate its storage. Release output with the library that allocated it.

## Cross the dimensions independently

The [query benchmark](fury-postgres/benches/query_page.rs) uses two Strategies. A `Source` supplies a typed, ordered `FeedRow` list from memory or PostgreSQL. A `Format` encodes that list as FuRy or JSON. The benchmark iterates the Cartesian product of sources and formats, after verifying that all pairs represent the same rows. Its separately named streaming measurement uses the PostgreSQL adapter's direct FuRy path.

In application code the database and language adapters implement separate boundaries. A binding chooses the driver adapter it needs. Add another database as its own crate with a driver projection, live test and equivalent benchmark. Add another language by calling the C ABI or providing its own host conversion. Both extensions reuse the wire implementation. The shared page, field names and types follow the same [wire contract](fury-core/README.md#wire-format).

The [examples map](examples/README.md) lists actual language and database combinations. The required [CI workflow](.github/workflows/quality.yml) selects checks by changed paths. Core changes exercise consumers on both sides. PostgreSQL changes exercise both the PyO3 and native paths. CI smoke-tests the benchmarks, while timings use repeated runs on one host.

## Design rules

| Principle | FuRy contract |
| --- | --- |
| Single responsibility | The core owns bytes, a database adapter owns driver types and connections, and a language binding owns conversion and lifetime at its boundary. The core dependency tree contains no SQL driver. |
| Open for extension | New adapters call the shared projected-row writer and bring their own live tests. A new database can produce an existing v3 page without editing the frame reader. |
| Substitutability | Benchmark sources return the same rows in the same order. Tests also compare pages assembled from memory with pages streamed from SQL. |
| Interface segregation | A native consumer using frames loads the ABI without PostgreSQL. The separate `fury-postgres-ffi` library exposes pool, query and statement calls. |
| Dependency direction | Bindings and drivers depend on the core's schema and wire contracts. The core has no knowledge of a host language or pool. |

The library separates query operations such as `fetch_page` from commands such as `execute_affected`. This follows command–query separation. CQRS adds distinct models for writes and reads in an application.

## Hotlap Grid

```mermaid
flowchart LR
    Game["Assetto Corsa GhostCar"] --> Watcher["C++ companion"]
    Watcher -->|"signed-in device token and file bytes"| Server["C++ HTTP server"]
    Browser["TypeScript frontend"] -->|"JSON and ghost files"| Server
    Steam["Steam OpenID"] -->|"verified identity"| Server
    Server --> PostgreSQL[("PostgreSQL daily attempts, sessions and circuits")]
    Server --> Disk[("Private ghost storage by SHA-256")]
    PostgreSQL --> Writer["Shared FuRy page writer"]
    Writer -->|"ordered v3 frames"| Client["Native or browser client"]
```

The HTTP layer controls routing and limits. A narrow store API binds SQL parameters and returns typed results. The attempt command serializes concurrent submissions per pilot and returns the original ID on a duplicate. The read path uses an ordered index and a bounded projection. The filesystem layer stages and streams bytes, and protects offline cleanup with the same directory lock used by the server.

The shared model binding is a facade over the Rust ABI. The database driver wrappers and the watcher upload body are adapters. The benchmark uses independent source and format strategies. This keeps changes in database selection, transport or codec from spreading across the rest of the app.

Hotlap currently stores authoritative writes and query projections in PostgreSQL. A transactional outbox and independent projections are the intended extension when MongoDB or ClickHouse have an application workload. The provided Rust database adapters and the Python–Go–C++ exchange can be tested independently.
