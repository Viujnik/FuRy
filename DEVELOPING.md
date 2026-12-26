# Start using FuRy

Work in a checkout with the bindings in it. The commands below run against the local source tree. Have Rust 1.94.1 or later available, then pick the language you use.

| Start here | Set up the model | Run the small example |
| --- | --- | --- |
| Python | Annotate a class that inherits `BaseModel` | Build with `FURY_PYTHON=python3.14 bash scripts/check-bindings.sh`, then run `target/bindings/current/venv/bin/python examples/python/memory/roundtrip/main.py` |
| Go | Compile a named struct with `fury.New[User]()` | `bash examples/go/run.sh memory` |
| C++20 | Give a struct's member names to `FURY_MODEL` and create `fury::Codec<User>` | `bash examples/cpp/run.sh memory` |
| Rust | Build a `ModelSchema` and open a `BinaryRecord` | `cargo run --locked -p fury-example-roundtrip` |
| Browser | Load the generated registry and read with `WasmRegistry` | `bash scripts/test-postgres-local.sh web-serve` |

Use the language guides for installation and linking. [Python](fury-py/README.md) · [Go](fury-go/README.md) · [C++](fury-cpp/README.md) · [Browser](fury-ts/README.md)

## Reproduce the dependency checks

Use the workspace lock with Rust 1.94.1. Run `cargo audit --deny unsound --deny yanked` with cargo-audit 0.22.2. Run the three npm lock audits and both Python checks from the [dependencies job](.github/workflows/quality.yml) with Node 22.14.0, pip-audit 2.10.1 and uv 0.9.13. The quiz export requires hashes. A failed check blocks admission. Check the [2A evidence](docs/readiness/evidence/2A.md) for the tested graph, remaining maintenance warnings and consumer results.

Use a separate environment for the [PostgreSQL benchmark](benches/README.md). The fast JSON case records msgspec 0.23.0. The SQL seed drops and recreates `users` in the selected database. Use a disposable instance and a new output directory for each run.

## Share the same model

Pick names and widths for the fields at the wire boundary. Python `int`, Go `int64` and C++ `std::int64_t` represent the same signed value. Use `str | None`, `*string` and `std::optional<std::string>` for the same nullable text. Go maps `DisplayName` to `display_name`. A `fury` tag overrides the spelling. In C++ pass the field once in the model declaration.

Try the [three-process example](examples/hotlap-grid/interop/README.md). Python writes a v3 frame, Go changes it, C++ changes it again and Python verifies the result. The sample ID exceeds JavaScript's safe integer range. Browser code uses `bigint` via `WasmRegistry` for such IDs. To generate TypeScript classes, the current CLI accepts trusted Python model definitions.

## Add a database

Choose your own database client, or enable a FuRy database adapter. For Python, select the `postgres` wheel feature to use `FuryDB`. `fetch_page` streams the projection into the shared wire writer. Use `fetch_one` or `fetch_all` when application code needs model objects. Bind input values as SQL parameters and put a limit on the query. Use your database layer for multi-statement transactions.

Go and C++ expose the same operations through their native PostgreSQL feature. Rust also provides MongoDB and ClickHouse read projections. The current [binding contract](ARCHITECTURE.md#binding-contract) lists collection support, editing, strict limits and remaining cross-language gaps.

## Send a page over HTTP

The HTTP route owns authentication, parameter parsing and status codes. For a list route, authorize access first, bind any cursor and tenant IDs as parameters, and order by a stable unique key. Return a bounded page with your chosen content type, such as `application/vnd.fury`. Serve the matching registry with the browser client and check the response status before decoding. A web framework or driver can remain the same when you adopt FuRy for one route. [Runnable SQL-to-browser path](examples/python/postgresql/browser-records/INTERNALS.md)

## Check one realistic path

The [examples index](examples/README.md) gives working commands by language and database. Start with one round trip. Then test a real query or the full Hotlap site. Each module has contract and defensive tests under `tests`. Run `bash scripts/check-rust.sh` for core and Rust adapters, the language checks above for consumers, and the live checks when a database query or wire behavior changes.

The [benchmark guide](benches/README.md) defines the work measured by each harness. It includes timings for open, field reads, updates, database pages, HTTP and memory. Compare timings only when the paths perform the same application work.
