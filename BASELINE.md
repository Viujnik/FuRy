# Production-readiness baseline

## Source and verification

The audited source is commit `615eab2df58fbcf4c04fcba597723c33d6d299fd` on `feat/rust-bindings`. Its parent is `67ea2cee6cf57176bf6df914ff259f35d387e03d`. The 21 December 2026 audit manifest (`manifest.json` SHA-256 `0961852961687136a52cd33185f573e760176f4fc8f03b146e4950e65946c1f4`) identifies 265 files. Each committed blob and Git mode matches that manifest; the 64 recorded deletions are absent. The snapshot is a reference for remediation, with findings retained. See [SDK contract](SDK_CONTRACT.md) and [architecture](ARCHITECTURE.md).

On 22 December 2026 the following project checks passed on a fresh copy of the exact snapshot with macOS 27.0.1 arm64, rustc/cargo 1.94.1, CPython 3.14.10, Go 1.25.3, Apple Clang 21, Node 20.19.5, PostgreSQL 15.17, maturin 1.14.1 and wasm-pack 0.15.0. The WASM builds used the release profile. The database checks used separate disposable clusters.

| Check | Result and coverage |
|---|---|
| `bash scripts/check-rust.sh` | PASS: format, workspace Clippy, tests, core without default features, Rust example, rustdoc and shell syntax. |
| `bash scripts/test-postgres-local.sh bindings` | PASS: fresh Python wheel with PostgreSQL, WASM/CLI conformance, identical 185-byte PostgreSQL pages from Python, Go and C++. |
| `bash scripts/test-postgres-local.sh web` | PASS: generated TypeScript/WASM consumed HTTP pages from PostgreSQL; Node smoke, with no full browser execution in this check. |
| `bash scripts/plan-quality.sh` with changed paths | All seven conditional job groups selected. Linux, CI dependency advisories, consumer compatibility, native/adapters/hotlap jobs require actual results. |

The earlier audit also records successful independent v2 fixtures, live MongoDB/ClickHouse and PostgreSQL TLS, base-wheel install, Go cgo, C++ tests and local web scenarios. These are historical results from the matched source. See the date-stamped audit reports `CONTRACTS.md`, `BENCHMARKS.md`, `STANDARDS.md` and `commands.jsonl` by the manifest above. They remain retained with the engineering audit evidence.

The feature push [CI run 51005480068](https://github.com/Viujnik/FuRy/actions/runs/51005480068) confirmed the F02 dependency blocker: RustSec failed on three findings for `serde_json` 1.0.150 and one denied warning (`pin-project-lite` 0.2.17 yanked); Python advisory checks failed with three unique IDs for `orjson` 3.11.6. npm advisories passed for the configured command. All other selected groups passed; `FuRy required` failed. GitHub reported that `develop` branch protection and required status checks were off. On 22 December 2026 the project owner expressly approved a one-time exception to the project's required-check policy for publication of this exact audited stage-0 baseline, with the failure documented. Changes to dependency versions belong to F02. Subsequent changes and releases remain subject to the project quality and release requirements.

## Supported scope and prerequisites

Use the [capability matrix in the SDK contract](SDK_CONTRACT.md#stage-0-capability-baseline) for the observed and intended operations. The target common profile is scalar records in Rust, Python, Go, C++ and TypeScript, bounded page operations in backend SDKs, browser page decode and an optional PostgreSQL backend feature. A production web application, nested-model resolution, general browser page encoding, shared frame editing, collections beyond available codecs, and additional database bindings require explicit scope decisions. Local demonstrations remain examples until their corresponding deployment profile is accepted.

| Component | Source and build baseline | Platform / minimum-version evidence |
|---|---|---|
| Rust and adapters | Core 0.2.0, adapter crates 0.1.0; Rust 1.94.1, locked Cargo dependencies | Local macOS arm64, CI target Ubuntu 24.04 and extended macOS 15/stable. No manifest MSRV declared; 1.94.1 is the documented build baseline. |
| Python | `fury-py` 0.1.0; PyO3 0.29.0; base `extension-module` and `postgres` builds | CPython 3.14 locally and 3.14.0 CI; minimum other interpreters/wheel platforms require clean installation evidence. |
| Go | `github.com/Viujnik/FuRy/fury-go`, `go 1.22` in go.mod, cgo, matching native library | Go 1.25.3 tested locally, Go 1.26.x in Ubuntu/macOS CI. Go 1.22 is the declared minimum and needs its own build check. |
| C++ | C++20, matching header and native library, compiler with C++20 and C link support | Local Apple Clang 21; Ubuntu 24.04/macOS 15 native CI matrix. Minimum compiler versions and Windows native packages remain unconfirmed. |
| TypeScript | `fury-ts` 0.1.0, wasm-bindgen 0.2.126, wasm-pack 0.15.0, TypeScript 5.9.3 test tooling | Local Node 20.19.5; Node 22.14.0 CI; wasm32-unknown-unknown; browser/Node minimum versions and package distribution require explicit installation/check matrix. |
| Databases | SQLx 0.9.0, MongoDB driver 3.10.2, ClickHouse driver 0.14.2 | PostgreSQL 15.17 local and 17 CI; MongoDB 8.0 and ClickHouse 26.8 CI. Server minima are release-scope decisions based on live tests. |

The above local evidence is specific to the named platform. Confirm actual CI before promoting a platform to release support. Stage 6 must publish minimum versions, package names, architectures, installation commands and conformance evidence for each adopted configuration. Native/Go and Python packages have separate optional PostgreSQL variants. Pin generated registry and WASM/native artifacts to the same compatible release.

## Compatibility policy

- Wire v3 is the current writer format; v2 remains readable. Preserve historical independent fixtures and golden bytes. Before additions, test old readers against compatible new output and new readers against old output. If a reader upgrade is needed, ship it first. An incompatible wire change requires explicit versioning and migration approval.
- Preserve the serialized schema and cache representation during F01. Version the registry/schema package independently of frame versions, validate schema and generated-artifact pairing, and retain a matched rollback set. F05 cache policy and F07 schema identity evolution require contract decisions.
- Native ABI handshake is version 1. Headers and library versions must match; retain existing layouts/status semantics for compatible extensions. Rebuild consumers and test the old client with the new compatible library; approve breaking ABI migrations before changing the version.
- Public SDK source compatibility is separate from wire compatibility. Preserve documented call shapes or add compatible entry points. The existing PostgreSQL core-to-adapter import migration, legacy global TypeScript decoder, Number-based getters and exact timestamp representation require documented migration and supported-consumer checks before removal/change. Stage 4 formalizes the public typed interface, including generic constraints. Stage 6 tests installed artifacts and the generator against the API reference.

## Benchmark baseline and budgets

The historical `BENCHMARKS.md` and its `raw/criterion`, `logs/core-bench.log`, `logs/query-bench.log`, `logs/native-bench.log`, `logs/quiz-profile.log`, `logs/orders.log`, `logs/quiz-load.log` and `logs/quiz-memory.log` are identified by the same audit manifest. Reproduce using the checked-in [benchmark guide](benches/README.md) and its harnesses, with release builds, the same source/consumer and workload. The measurement host used macOS arm64, Rust 1.94.1, PostgreSQL 15.17, CPython 3.14.10 and Node 24.22.1 for HTTP. CPU model and thermal conditions were unavailable.

| Workload | Observed baseline |
|---|---|
| Core 12-field row (including 8 KiB bytes), projection encoding / three-field read | 0.865 / 0.399 µs, Criterion, 40 samples per variant, 0.5 s warmup, 1 s target measurement. Other formats may materialize different amounts of data. |
| PostgreSQL 1,500 ordered two-field rows | 811.02 µs materialized FuRy, 853.73 µs direct page, 808.92 µs JSON. 30 samples, 0.4 s warmup, 1 s measurement. |
| Native page with 1 KiB bytes per row, 1,500 rows | 141.75 µs two copies, 81.395 µs Rust-owned transfer; benchmark ownership variants, not unrestricted foreign-pointer reuse. |
| Quiz, 8 concurrent clients, two 2 s repeats | FuRy 4,204–4,209 completed requests/s, p99 3.23–3.25 ms; JSON direct 3,245–3,251 requests/s, p99 3.88–3.96 ms. Short closed-loop load. |
| Orders, single HTTP request | FuRy p50 1.197 ms, JSON direct 1.159 ms; gzip 3,870 vs 3,485 bytes. |

Future comparisons verify equal typed results including exact integers and time precision, identical ordering and work; measure p50/p95/p99, throughput, encoded/transport bytes, allocation count, copied bytes and RSS/peak memory where applicable. Separate encode/decode, materialization, DB transport and end-to-end timings; record row counts, field sizes, concurrency, duration, runtime, versions, raw samples/variability and build profile. No universal speed claim follows from these local results. Stage 3 requires the owner's pool/deadline/termination requirements for the intended application; stage 7 requires web limits if deployed; stage 8 requires the owner's machine, workload distribution, duration, concurrency, latency/memory/throughput budgets and failure tolerances before production admission. Numeric product budgets are open.

## Audit findings, acceptance and evidence traceability

The historical `MATRIX.csv` is keyed by `(source, id)`. It contains 2,003 rows, including 336 applicable (76 PASS, 28 FAIL, 232 NOT TESTED), 237 N/A and 1,430 undecided (582 BLOCKED and 848 provisionally classified NOT TESTED). Applicability and status are distinct. The following cross-reference carries the relevant identifiers forward; update evidence against the same keys as each package is implemented. No historical finding is closed by this baseline.

| Stage | Scope and relevant audit keys | SDK | Acceptance evidence |
|---|---|---|---|
| 1 | F01 confirmed `ModelSchema` lookup defect; F05 observed cache policy discrepancy. `CWE-5.1/CWE-440`, `Rust-API-Guidelines/C-CUSTOM-TYPE` | 01, 02, 04, 05, 09 | Deserialized lookup, old cache/v2/v3 fixtures; failure preserves registry revision and content; explicit cache policy and schema signatures. |
| 2 | F02 dependency findings. `RustSec/lock`, `OSV-PyPI/pinned`, `OSV-npm/pinned` | 09, 12 | Effective dependency graph, dated advisory results, disposition per finding and exceptions, locked regression builds for consumers. |
| 3 | F03 cancellation and F04 empty-result projection. `PyO3-async-0.29.0/cancel`, `SQLx-0.9.0/statement-cache`, `MongoDB-3.10.2/limit`, `ClickHouse-0.14.2/cursor` | 03, 05, 06, 07, 08 | Exact query signatures and result/argument/error/lifecycle contracts; zero/one/many rows, limits, typed identical pages, cancellation and pool recovery evidence. |
| 4 | F07 artifact alignment/type precision; record, page, edit and collection work. `Rust-API-Guidelines/C-FAILURE`, `js-sys-0.3.103/copy` | 01–05, 07, 09, 10 | Versioned public signatures, generic/constraint specifications, type tables, idiomatic reference consumers and historical/independent fixtures. |
| 5 | ABI and ownership evidence gaps. `Rust-Reference-1.94.1/repr-C`, `Rust-Reference-1.94.1/UB`, `Rustonomicon-1.94.1/unwind`, `Rust-std-1.94.1/slice`, `Go-1.25.3/pin`, `PyO3-0.29.0/bytes` | 06, 07, 11 | Explicit signatures/status/lifetime, supported concurrency and error transitions, allocator/layout/ABI-version checks, applicable memory tooling and consumer tests. Miri was unavailable during audit. |
| 6 | F08 API/docs/metadata. `Rust-API-Guidelines/C-CRATE-DOC`, `C-EXAMPLE`, `C-FAILURE`, `C-METADATA`, `C-CUSTOM-TYPE`, `C-DEBUG`; `ANSSI-Rust-Guide/MEM-FORGET-LINT`; applicable NIST SSDF tasks | 07, 09–12 | Public signature reference matches real packages and generated classes, compile/type-check examples, clean install, versions/metadata, provenance and documented CI. |
| 7 | F06 web profile, F09 DB/file consistency. `ASVS-5.0.0` relevant rows incl. `2.3.3`, `5.2.4`, `7.2.4`, `7.3.1` and other applicable rows | 03, 05, 06, 08, 10 | Adopt scope before production web deployment; ownership of HTTP operations, controlled integration/environment tests, failure consistency and storage/session bounds. |
| 8 | Historical benchmark evidence, ATAM scenario requirements and SDK efficiency | 11 | Repeated equivalent-work release measurements, long-run stability, p50/p95/p99, throughput and memory against owner-approved budgets. |
| 9 | All applicable remaining matrix rows and SDK profiles | 01–12 | Trace each requirement to versioned artifacts, tests, CI and an explicit documented disposition of residual risks. |

## Applicability boundaries and unresolved decisions

- Rust API Guidelines, ANSSI Rust recommendations and selected Rust/driver API contracts apply to the library and language/ABI surfaces in scope. Use the audited criterion identifiers and exact cited revisions. Expand evidence at stages 1–6; library tests alone do not exhaust unsafe behavior conditions.
- ASVS 5.0.0 applies to selected deployed web applications and their infrastructure, with local examples distinguished from a production service. Stage 7 must decide scope, environment and requirements before applying the unresolved rows. CWE 5.1 is a classification aid, with preliminary classes requiring review, not a certification target.
- NIST SSDF SP 800-218 v1.1 uses applicable development/release tasks, including provenance and supply-chain evidence at stage 6. Organizational controls require owner and organizational records. ATAM needs stakeholder scenarios and agreed quality attributes before claiming a completed assessment.
- NASA-STD-8739.8B requires mission classification, agreed tailoring, hazards and independent evidence. ISO/IEC 25010:2023 full source was unavailable. No claim of conformity is established; decide these profiles only for an actual regulated deployment and obtain the missing sources and evidence.
- Owner decisions remain open for strict empty-result projection and database deadlines/close (stage 3), cache persistence semantics (stage 1, F05), collection/edit/browser-encode scope and schema migration (stage 4), distribution platforms and versions (stage 6), production web scope (stage 7), and quantitative product service limits (stage 8). Unsupported capabilities stay visible in the matrix.
