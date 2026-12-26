# FuRy SDK contract

Status: production-readiness baseline and target contract. Current API observations describe the audited source committed as `615eab2df58fbcf4c04fcba597723c33d6d299fd` on `feat/rust-bindings` (parent `67ea2cee6cf57176bf6df914ff259f35d387e03d`). Target requirements become supported guarantees only after implementation and conformance testing.

Sections 2–3 preserve the observed baseline and original scope options. The [target profile](docs/readiness/TARGET_ARCHITECTURE.md#product-boundary) and [migration policy](docs/readiness/COMPATIBILITY.md) supersede the earlier pending choices. SDK-01 through SDK-12 remain acceptance requirements.

**Implemented delta for 1A.** Rust `ModelSchema` restores its name index on successful Serde decoding. Semantic validation remains explicit for direct callers and precedes registry publication. The stored shape, cache format and frame versions are preserved. [Contract](docs/readiness/tasks/1A.md#public-contract) · [Local evidence](docs/readiness/evidence/1A.md)

**Implemented delta for 1B.** Rust `SchemaRegistry::insert` and `insert_stable` register in memory. Use one `get_all_schemas` capture and `encode_schemas` for a selected snapshot of up to 4 MiB. The caller owns publication and the legacy cache calls retain their failure policies. [Contract](docs/readiness/tasks/1B.md#public-contract) · [Local evidence](docs/readiness/evidence/1B.md)

**Implemented delta for 3A.** Rust, Python, Go and C++ expose timed PostgreSQL pools with separate acquisition and statement limits. ABI 1 adds `fury_pg_connect_timed`. Existing connect calls retain the driver and server policies. Rust and Python support awaitable shutdown. Go drains readers in `Close`. C++ and C require all calls to return before releasing the handle. [Contract](docs/readiness/tasks/3A.md#public-contract) · [Local evidence](docs/readiness/evidence/3A.md)

**Implemented delta for 3B.** The PostgreSQL SDKs validate static models and bounds before dispatch and check the SQL projection on actual rows. Empty many and page results carry no projection evidence. Exactly-one preserves the actual count in Rust and Python and rejects a second row in native clients. Bounded results are atomic at the SDK boundary. [Contract](docs/readiness/tasks/3B.md#public-contract) · [Local evidence](docs/readiness/evidence/3B.md)

**Implemented delta for 3C.** MongoDB and ClickHouse remain independent experimental Rust adapters. MongoDB applies the effective limit on the server and rejects invalid flat projections before dispatch. ClickHouse validates the typed cursor and enforces the local page bound. Both discard incomplete pages on failure. [Contract](docs/readiness/tasks/3C.md#public-contract) · [Local evidence](docs/readiness/evidence/3C.md)

### Normative operation sheets for the next release

| Contract | Signature, bounds, errors and acceptance |
|---|---|
| Schema and registry | [Restoration](docs/readiness/tasks/1A.md), [memory and export](docs/readiness/tasks/1B.md) |
| Database | [Pool and close](docs/readiness/tasks/3A.md), [four-language PostgreSQL surface](docs/readiness/tasks/3B.md), [optional drivers](docs/readiness/tasks/3C.md) |
| Records and pages | [Shared semantics](docs/readiness/tasks/4A.md), [Rust](docs/readiness/tasks/4B.md), [Python](docs/readiness/tasks/4C.md), [TypeScript](docs/readiness/tasks/4D.md), [Go and C++](docs/readiness/tasks/4E.md) |
| Native boundary and delivery | [ABI 1](docs/readiness/tasks/5A.md), [installation](docs/readiness/tasks/6A.md), [compatibility gates](docs/readiness/tasks/6B.md) |

## 1. Purpose

An application developer should be able to declare a model, exchange a single record or a bounded page, and use an available database adapter through the ordinary conventions of their language. Python is the ergonomic reference. Rust, Go, C++ and TypeScript retain their own type systems, naming, error handling and lifecycle idioms.

Equivalent operations have equivalent wire values, accepted inputs, failure semantics and resource guarantees. The high-level SDK is the normal application API. The C ABI is a separate, versioned interface for binding authors and advanced native integration.

## 2. Current public API and examples

| SDK | Model and single-record API | Page API | Database API | Developer-facing lifecycle |
|---|---|---|---|---|
| Rust | `ModelSchema`, `FieldSchema`, `BinaryRecord`, `set_field`, `finish`, `from_raw_bytes`, `get_field_value`, `update_field` | `PageWriter`, `PageReader` | PostgreSQL `DatabasePool` / `QueryExecutor`; separate MongoDB and ClickHouse crates | Rust ownership and borrows; explicit record construction |
| Python | Annotated `BaseModel` subclass, keyword constructor, `to_bytes`, `from_bytes`, field assignment, `update_field` | PostgreSQL `fetch_page` returns bytes; `fetch_all` returns models. No general public in-memory page codec on `BaseModel` was found | Optional `FuryDB.connect`, awaitable `fetch_one`, `fetch_all`, `fetch_page`, `execute` | Model objects use normal Python lifetime; explicit public pool shutdown requires a contract decision |
| Go | Named struct, `fury.New[T]()`, `Encode`, `Decode` | `EncodePage`, `DecodePage` | Optional `ConnectPostgres`, `Execute`, model `FetchOne`, `FetchAll`, `FetchPage` | `Model.Close()` and `Postgres.Close()`; returned values own their data |
| C++20 | Struct, `FURY_MODEL` / `FURY_FIELD`, `fury::Codec<T>`, `encode`, `decode` | `encode_page`, `decode_page` | Optional `fury::Postgres`, `fetch_one`, `fetch_all`, `fetch_page`, `execute` | RAII for codec, pool and internal native resources; owning return values |
| TypeScript / JavaScript | Generated classes, `WasmRecord`, `WasmRegistry.openRecord`, field accessors, `toFinishedBytes` | `WasmRegistry.decodePage`, legacy global `decodePage`; no equivalent public page encoder identified | Consumes pages delivered by the application | Explicit registry/record disposal; some generated-model usages access `$record` directly |

Source locations and reference consumers:

| SDK | Public implementation | Representative consumer |
|---|---|---|
| Rust | `fury-core/src/encoder/buffer.rs`, `fury-core/src/encoder/buffer/edit.rs`, `fury-core/src/encoder/page.rs`, `fury-core/src/encoder/page/write.rs`, `fury-postgres/src/executor.rs` | `examples/rust/memory/roundtrip/src/main.rs`, `examples/rust/mongodb/laps/src/main.rs` |
| Python | `fury-py/src/models.rs`, `fury-py/src/db.rs` | `examples/python/memory/roundtrip/main.py`, `examples/python/postgresql/quick-quiz/` |
| Go | `fury-go/codec.go`, `fury-go/postgres.go` | `examples/go/memory/roundtrip/main.go`, `examples/go/postgresql/records/main.go` |
| C++ | `fury-cpp/include/fury/codec.hpp`, `fury-cpp/include/fury/postgres.hpp` | `examples/cpp/memory/roundtrip/main.cpp`, `examples/cpp/postgresql/records/main.cpp` |
| TypeScript | `fury-ts/src/lib.rs`, `fury-ts/src/record.rs`, `fury-ts/src/record/numbers.rs`, `fury-ts/src/page.rs`, `fury-cli/src/generators/typescript.rs` | `examples/python/postgresql/browser-records/records.ts`, `fury-ts/tests/interop/consumer.ts`, `examples/hotlap-grid/frontend/src/app.ts` |

### Observed developer-experience gaps

- Rust's record API requires a dynamic schema, field-name calls and explicit finalization. A typed application layer deserves consideration while retaining the existing low-level API.
- Python gives the shortest model declaration and field edit path. A general in-memory typed page API and a documented pool shutdown contract would make it more complete.
- Go and C++ already offer practical typed single-record and batch interfaces. Encoded-frame edits and broader collection type support remain pending.
- TypeScript has a convenient isolated registry page decoder. The generated classes and browser-records example still require low-level record access for exact large integers, disposal and some page traversal. High-level typed results and generated properties should resolve these gaps.
- Installation currently differs by package and platform, especially the native libraries, include paths, Go cgo build and WASM/registry artifacts. The supported distribution must make these prerequisites discoverable and reproducible.

## 3. Supported profiles

Each release publishes an operation × language × adapter × wire-type capability matrix. Classify combinations as supported, experimental, or unavailable, and link each supported cell to a conformance test or documented scenario. Backend SDKs can select optional database adapters. Browser clients consume pages over the application's transport. The database capability matrix must evolve independently of the in-memory codec matrix.

| Profile | Included operations | Target scope |
|---|---|---|
| Scalar record | Declare/reuse typed model, encode, decode, read fields | Rust, Python, Go, C++, TypeScript |
| Scalar page | Encode typed rows and decode an ordered bounded batch | Required for backend SDKs; TypeScript bounded page decoding is required, page encoding is tracked as a separate capability decision |
| Record editing | Update selected fields of an existing frame while retaining compatible unknown fields | Explicit shared capability; bring pending backend implementations into conformance when this profile is enabled |
| Collections | Lists and maps with defined type, limits and round-trip semantics | Core and Python currently provide collection support; plan parity for other SDKs based on the adopted profile |
| PostgreSQL | Exactly-one fetch, bounded-many fetch, wire page fetch, affected-row execution | Rust, Python, Go and C++ |
| MongoDB / ClickHouse | Ordered bounded projections with the driver's documented semantics | Rust currently; additions require their own supported adapter profiles |

Nested object resolution, new database bindings, browser-side page production and new wire types require explicit scope decisions. A release must expose a consistent, complete supported profile even while other profiles are experimental. Missing capabilities remain visible in the matrix and release notes.

### Stage 0 capability baseline

The following pairs show observed baseline / release target. `S` = supported in the stated local baseline scope or required as a release target, `E` = experimental (partial implementation, unresolved contract or incomplete evidence), `U` = unavailable. A baseline S records the demonstrated operation, not a production assurance or installed platform guarantee. Target S requires the complete SDK acceptance criteria before release. E targets require a profile decision before claiming support.

| Profile | Rust | Python | Go | C++ | TypeScript | Evidence and remaining checks |
|---|---|---|---|---|---|---|
| Scalar record | E/S | S/S | S/S | S/S | E/S | Core wire and projection tests, Python record contract, native codec tests, CLI interop. Rust and TS require a typed high-level path and equivalent fixtures (stage 4). |
| In-memory scalar page encode/decode | E/S | U/S | S/S | S/S | U/E (encode) | Core page writer tests, native codec tests. Python needs a general public page API; browser encoding is a separate scope decision (stage 4). |
| Bounded page decode in browser | U/U | U/U | U/U | U/U | E/S | `WasmRegistry.decodePage`, CLI interop and browser-records smoke. Require typed results and exact values, browser lifecycle and real-browser checks (stages 4–6). |
| Finished-frame edit | S/E | S/E | U/E | U/E | E/E | Core wire tests, Python record tests, WASM record edit and interop. Adopt or defer the shared edit profile; test preservation of unknown fields and rejected-edit rollback (stage 4). |
| Collections | S/E | S/E | U/E | U/E | U/E | Core and Python list/map tests; TypeScript generator rejects these types. Decide supported shapes, bounds and parity (stage 4). |
| PostgreSQL | E/S | E/S | E/S | E/S | U/U | Rust contract/TLS, native contract, Python/Go/C++ page comparison. F03/F04 lifecycle and empty projection decisions, error and parameter conformance (stage 3). |
| MongoDB and ClickHouse | E/E | U/U | U/U | U/U | U/U | Separate Rust adapter live contracts; declare an adapter profile and versions before supported release (stages 3, 6). |
| Nested objects with schema resolution | U/E | U/E | U/E | U/E | U/E | Opaque core Object values do not resolve nested models; adoption and resolution policy are open (stage 4). |

Source and test provenance is anchored in [the architecture](ARCHITECTURE.md) and [the baseline and acceptance plan](BASELINE.md). The browser profile consumes a page from the application's transport. The required backend common profile is scalar record and ordered bounded scalar pages; the PostgreSQL profile is optional at installation and required for backend SDKs when enabled. The E targets reflect stage-0 uncertainty. Use the target profile above for the current selection.

For the required shared scalar profile, the core `FieldType` variants are `Bool`, `Int8`/`Int16`/`Int32`/`Int64`, `UInt8`/`UInt16`/`UInt32`/`UInt64`, `Float32`/`Float64`, `String` (UTF-8), `Bytes`, `Uuid`, `Date` (civil date) and `DateTime` (timestamp), with documented nullable/missing handling for each field. A released profile must test boundary values, both explicit null and missing representations where the wire distinguishes them, and exact 64-bit integers and declared temporal precision. Host-specific defaults and the separate SQL parameter type matrix are documented alongside each mapping. Any intentionally unsupported combination must be recorded in the capability matrix before release. Existing default `DecodeLimits` are 16 MiB, 4,096 fields, 100,000 collection items and total values, depth 16 (`fury-core/src/encoder/limits.rs`). Page bounds also apply; these codec limits do not establish allowable application load. Stages 3–4 must specify applicable operation bounds and confirm at-limit and over-limit behavior.

## 4. Semantic requirements

`MUST` denotes a release acceptance requirement for an adopted capability. `SHOULD` denotes a design preference whose alternative requires a documented trade-off.

| ID | Contract | Acceptance criterion |
|---|---|---|
| SDK-01 | A high-level model is declared once using native language types and explicit wire-name mapping where necessary. | A developer can declare and reuse the equivalent model without writing wire tags, constructing ABI cells or reproducing schema metadata by hand for every operation. |
| SDK-02 | Scalar record encoding and decoding MUST preserve the declared value and type. | All participating SDKs exchange independent golden fixtures successfully, and codecs produce conforming bytes for equivalent declared values. |
| SDK-03 | A supported page operation MUST preserve row order and values, enforce a documented bound and handle the empty page. | Equivalent record sequences round-trip, including empty and bounded pages. An operation that fails returns its declared error state without exposing a partial result. |
| SDK-04 | A supported encoded-frame edit MUST preserve unmodified values and supported unknown-field retention semantics. | Editing an existing frame succeeds consistently across participating SDKs; a rejected edit preserves the previous finished record. Re-encoding a materialized host object is a separately documented operation. |
| SDK-05 | Numeric, temporal, text, binary and nullable types MUST have documented language mappings. | Tests compare declared integer widths, Unicode, binary data, UUID, date and timestamp precision, and the defined distinctions between missing, `null` and empty values. Precision loss requires an explicit documented conversion. |
| SDK-06 | The high-level SDK MUST own internal conversion, validation and resource cleanup. | Ordinary application callers operate on native values and SDK-managed handles. Tests cover ownership after return, cleanup on success and failure, documented closure and permitted concurrency. |
| SDK-07 | Errors MUST use native language conventions and comparable semantic categories. | Equivalent contract violations identify the same category: invalid type or value, limit, incompatible schema, invalid data, cardinality, lifecycle or database failure, as applicable. Meaning and context are documented. |
| SDK-08 | Optional database query APIs MUST document result shape, ordering responsibility, bound, parameter typing and failure semantics. | Identical supported ordered queries return equivalent typed rows or wire pages. Exactly-one and bounded-many contracts hold consistently. Connection lifetime and deadline/termination guarantees are documented and tested. |
| SDK-09 | Wire, schema, ABI, SDK and generated-artifact versions MUST have an explicit compatibility policy. | Historical readers/fixtures and supported clients are tested. Compatible upgrades are additive where possible. Breaking changes have an approved version and migration plan before release. |
| SDK-10 | The standard API MUST be comparable in convenience across participating languages. | Comparable runnable examples use native model declarations, ordinary encode/decode or query calls, and no routine access to ABI structs, raw frame parsing or WASM record internals. Any necessary additional steps are justified in the language guide. |
| SDK-11 | High-level convenience MUST retain a bounded, efficient execution path. | Compare equal values and work with the audited baseline in release builds. Record latency, throughput, allocations/copies and peak memory where relevant. Evaluate agreed performance budgets from the product profile. |
| SDK-12 | Every supported profile MUST have an installable documented entry point. | A consumer installs the intended package or native distribution in a clean environment and runs the reference example on each supported platform. Optional features and generated artifacts are versioned and documented. |

## 5. Native type and behavior decisions

| Concern | Target public contract |
|---|---|
| Model names and fields | Stable wire names. Native names and explicit aliases use the language's convention. Duplicate or incompatible declarations have a documented error. |
| Integer widths | Explicit interpretation on every SDK. Python default `int` remains documented as Int64; width annotations remain available. Native Go/C++/Rust types follow declared wire widths. New exact TypeScript Int64/UInt64 APIs expose `bigint` directly. |
| Optional values | Define missing, explicit null, empty and present values in the wire contract. Specify where a host convenience API intentionally collapses states and offer a documented exact representation for profiles requiring lossless distinction. |
| Date and timestamp | Civil date and wire timestamp remain distinct. Preserve declared timestamp precision in an exact API. Conversion to JavaScript `Date` is an explicit millisecond-precision convenience. |
| Text, bytes and UUID | UTF-8, binary data and UUID values have stable cross-language representation. Expose host-native types or documented standard representations. |
| Errors and edits | Use `Result` in Rust, exceptions in Python/C++, errors in Go and exceptions or typed errors in TypeScript. Preserve the same observable semantics for equivalent operations. |
| Schema isolation | Multiple model sets and versions may coexist under the supported registry policy. Match the schema and generated SDK artifacts before exchange according to the agreed version contract. |

The legacy global TypeScript decoder and generated Number-based getters need an explicit migration path. New exact-value entry points may coexist with legacy APIs until the version policy allows their retirement.

## 6. Public SDK versus C ABI

```text
Application code
    native typed models, errors, pages and queries
        ↓
Language SDK
    schema compilation, conversions, ownership and lifecycle
        ↓
Native C ABI (where used) / PyO3 / WASM / direct Rust
        ↓
Rust core and optional database adapters
```

The C ABI retains its explicit handles, status values, ownership documentation and version handshake. Its consumers are binding authors and native integrators. Ordinary Go and C++ callers use SDK codecs and database objects. Python uses PyO3, and browser TypeScript uses WASM. Rust can access the core directly or use a typed application-facing adapter.

- Go may require a documented `Close` for a long-lived codec or connection pool, following the normal `defer` pattern. Per-call native temporary objects must be SDK-managed.
- C++ uses RAII and owning values; ordinary code should rely on scope-based lifetime management. Borrowed native handles remain an advanced integration facility.
- Python uses ordinary model objects. Specify deterministic closure for long-lived database resources and asynchronous operations.
- TypeScript can explicitly dispose a long-lived registry or intentionally borrowed/lifetime-bound object through a documented SDK method. Plain decoded application values are independent. Routine typed record operations should hide WASM-native cleanup and `$record` access.
- Rust uses native ownership and borrow semantics. Provide a clear high-level path for typed values and retain existing explicit record/page APIs for advanced and performance-sensitive operations.

Names, signatures and implementation deltas are specified in the operation sheets above. Unchanged APIs retain their baseline declarations. An unsupported profile is never inferred from a similarly named low-level method.

Each implementing work package must implement and verify the concrete public API for the operations in its scope. The specification includes exact language-level signatures, parameter names and defaults, generic parameters and their compile-time bounds or runtime constraints, accepted types and conversions, return types and shapes, error types/categories and conditions, and observable operation semantics. Cover cardinality, ordering, missing/null/empty, bounds, precision, ownership, lifecycle, concurrency, error postconditions and compatibility where applicable. Compile or type-check representative calls and test both accepted and rejected inputs against this specification. Stage 1 owns schema APIs, stage 3 owns database operations, stage 4 owns model/record/page/edit/collection and generated SDK APIs, stage 5 owns ABI and resource contracts, and stage 6 reconciles the complete reference with the installed artifacts. Stage 0 records the baseline and these obligations.

For example, the current Go declaration is `func New[T any]() (*Model[T], error)` (`fury-go/codec.go`). Its static bound is `any`, while the implementation requires a named struct with supported exported field types and rejects invalid model declarations at runtime. The current C++ `template<class Row> class Codec` relies on `Row::fury_fields`, supports one to 4096 fields, and imposes construction and assignment requirements through its implementation (`fury-cpp/include/fury/codec.hpp`). These observations illustrate why a complete public reference must describe both the signature and its constraints. They do not select a replacement interface.

## 7. Equivalent reference scenarios

Maintain a small common typed model with stable wire field names and documented mappings. Use identical input values and independent fixtures in language-specific examples. For every adopted profile, demonstrate:

1. Declare the model and perform one record round-trip.
2. Encode/decode a bounded page of the same records where page encoding is supported.
3. Perform an edit through the public SDK where editing is supported, checking unchanged fields.
4. Read the same ordered PostgreSQL projection through `fetch_one`, bounded `fetch_all` and `fetch_page` on backend SDKs that support those operations.
5. Consume the wire page in the typed browser SDK where that profile is supported.

Each example is an ordinary consumer of the documented public API. The common scenarios complement the existing interop and wire fixtures. They must cover supported type and error variants through separate conformance tests.

For SDK-10, record for each equivalent runnable example the number of setup commands, model declarations, public calls in the operation, explicit conversions, and per-operation cleanup calls. Count manual ABI cells/raw frame parsing/internal record accesses on the ordinary path; the target count is zero. Compare with the baseline example and document any language-required additional work, including long-lived resource cleanup. For SDK-06, test independent returned values after the producing resource is released where ownership is promised, and success/error cleanup. For SDK-11, use the matching workload and measured quantities in [BASELINE.md](BASELINE.md#benchmark-baseline-and-budgets); latency and memory budgets remain product-profile decisions.

## 8. Production-readiness gate

Close SDK-01 through SDK-12 for each adopted supported profile. Publish the exact capability matrix, compatibility policy and known limitations with the release. Validate representative examples in a clean installation and include the applicable conformance jobs in the existing quality workflow. Benchmark any change that adds conversion, materialization, copies or ownership transitions. Review the final API and examples across languages as a cohesive product.

Source provenance: `ARCHITECTURE.md` (Binding contract), `DEVELOPING.md`, `examples/README.md`, language README files and the implementations listed above. The baseline was reviewed against the 21–22 December 2026 audit reports and the exact committed snapshot was verified. The three stage-0 local project checks passed on 22 December; conditions and remaining limits are recorded in [BASELINE.md](BASELINE.md).
