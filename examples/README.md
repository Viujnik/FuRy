# Examples

Small projects use `examples/<language>/<database>/<project>`. Choose `memory` for a sample without a database. The first directory names the language hosting the application.

| Language | Data source | Project | Run from the repository root |
| --- | --- | --- | --- |
| Rust | Memory | [Round trip](rust/memory/roundtrip) | `cargo run --locked -p fury-example-roundtrip` |
| Rust | MongoDB | [Lap data](rust/mongodb/laps) | `cargo run --locked --release -p fury-example-mongodb-laps -- all 1500` |
| Go | Memory | [Native round trip](go/memory/roundtrip) | `bash examples/go/run.sh memory` |
| Go | PostgreSQL | [Native query](go/postgresql/records) | `bash scripts/test-postgres-local.sh native` |
| C++ | Memory | [Native round trip](cpp/memory/roundtrip) | `bash examples/cpp/run.sh memory` |
| C++ | PostgreSQL | [Native query](cpp/postgresql/records) | `bash scripts/test-postgres-local.sh native` |
| Python | Memory | [Record round trip](python/memory/roundtrip) | `target/bindings/current/venv/bin/python examples/python/memory/roundtrip/main.py` |
| Python | PostgreSQL | [Browser records](python/postgresql/browser-records/INTERNALS.md) | `bash scripts/test-postgres-local.sh web-serve` |
| Python | PostgreSQL | [Quick Quiz](python/postgresql/quick-quiz/README.md) | `bash examples/python/postgresql/quick-quiz/run.sh` |

The [Hotlap Grid project](hotlap-grid/README.md) combines a C++ site, a C++ companion and a TypeScript frontend. PostgreSQL holds attempts and accounts. Its [interop example](hotlap-grid/interop/README.md) runs Python, Go and C++ processes against the same Rust format.

Use `bash scripts/check-bindings.sh` for the Python memory example. Use the local PostgreSQL runners to build the PostgreSQL-enabled wheel and run their examples.
