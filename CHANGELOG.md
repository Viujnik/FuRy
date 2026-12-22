# Changelog

## Unreleased

- `fury-core` 0.2 moves the PostgreSQL adapter into `fury-postgres`. Add that dependency and import `DatabasePool`, `QueryExecutor` and `SqlValue` from its crate root. Applications using SQLx directly handle its error in their database layer. The wire reader still supports v2 and v3.
- Enable the Python `postgres` build feature to include `FuryDB`. The base wheel contains the model codec. Python model constructors validate required fields immediately and field assignment updates the encoded record. Runtime class definitions keep schemas in memory.
- Stream PostgreSQL results into Python models and keep prepared queries separate by their parameter types. Go and C++ typed queries reuse Rust's page allocation via a new PostgreSQL ABI symbol. Rebuild the clients and native library together.
- Bound Python PostgreSQL results by the same aggregate budget as native pages and add `SqlNull` for explicitly typed parameters. PostgreSQL errors no longer echo driver text. Native calls distinguish a driver failure from a bad projection or result limit.
- Preserve `__slots__` in Python models. Generate TypeScript UUID fields and fail explicitly on unsupported field types.
- Pin a patched archive dependency for the optional Quick Quiz codec comparison. That comparison requires Node.js 22 or newer.
- Add the versioned Rust native ABI and small Go consumers for in-memory frames and PostgreSQL. Organize tests and benchmarks by crate and examples by language and database.

- Add an order-feed example that compares small and large pages with JSON, Protobuf, and Apache Fory.
- Write wire v3 for both records and pages. Automatically shorten integers and short strings. Read v2 frames for migration. Add a GeoNames benchmark.
- Bind Python queries to the schema on the supplied class. Add namespaced schema IDs and isolated WASM registries with exact bigint page values.

- Add a runnable PostgreSQL-to-browser example and verify it in the interoperability job.
- Validate code generation destinations before writing and replace each generated file atomically. Reject invalid registry and model source paths.
- Add wire-v2 validation, legacy fixture compatibility and bounded frame decoding.
- Reject PostgreSQL narrowing overflow, ambiguous result aliases and incompatible SQL types for nullable columns.
- Build the concrete SQLx PostgreSQL driver with Rustls. Pin the workspace lockfile and update affected benchmark dependencies.
- Expose exact 64-bit integer access in WASM. Reject unsafe, fractional or out-of-range integer writes through JavaScript Number. Generated TypeScript realizes edits before serialization.
- Check clean Python and WASM installs, deterministic TypeScript generation, binary fixtures, interop, dependency advisories and benchmark scenarios in the quality workflow.
