# FuRy target architecture

**Design baseline after f8680ae. Implementation pending.** This is the decision record for the next library release. It supersedes the alternatives and open choices in the [December review](../../ARCHITECTURE_DECISIONS.md) and the stage-0 target column. It does not change installed behavior. [Requirements](../../PRODUCT_REQUIREMENTS.md) define outcomes, [compatibility](COMPATIBILITY.md) defines transitions and the [implementation schedule](README.md) assigns operations to tasks. Each task contains its API delta. These are engineering decisions for the library profile, not an external deployment SLA.

## Product boundary

Ship one composable record and bounded-page library. Rust, Python, Go and C++ produce and consume ordered scalar pages. TypeScript produces individual scalar records and consumes bounded pages. PostgreSQL is optional at installation, required in the backend database profile. No framework, remote schema service, ORM, implicit database, dynamic plugin loader or universal driver interface. Local demonstrations stay local. Keep MongoDB and ClickHouse Rust adapters experimental with their current semantics and live tests. Do not start new SDK ports, browser page encoding, shared collection support or nested object resolution in this release.

| Capability at target | Rust | Python | Go | C++20 | TypeScript |
|---|---|---|---|---|---|
| Scalar model, record encode/decode | typed codec | annotated class | named struct | described struct | generated exact codec |
| Bounded page | read/write | read/write | read/write | read/write | read |
| Preserve unknown payloads on encoded edit | BinaryRecord | model | unavailable | unavailable | scoped record |
| Collection compatibility only | existing | existing | unavailable | unavailable | no generated support |
| PostgreSQL | async | awaitable queries | blocking | blocking | unavailable |
| Other DB adapters | experimental | unavailable | unavailable | unavailable | unavailable |

The two optional editing and collection rows are outside the shared release promise. Existing calls, including low-level WASM object utilities and opaque Rust values, retain regression coverage. A materialized object does not own unknown frame entries. Declaring a capability unavailable is preferable to a serializer silently discarding data.

## Boundaries and operation

```text
Dependencies
  application → language SDK → PyO3 / native ABI / WASM / typed Rust → core
  application → optional database integration → driver + core
  CLI → trusted descriptor producer → selected snapshot → generated SDK + manifest
  core → scalar and schema types, limits, framing and editing

One PostgreSQL page
  bound query → pool lease → first PgRow → column ordinals once
              → row borrows → PageWriter → owned bytes on stream completion
              → matched transport profile → scoped decoder → owned application rows
```

Driver buffers live only until the current append returns. The writer debits a successful row once. A later error drops the private result. The application owns SQL, ordering, transport limits and profile negotiation. A native page may take ownership of the Rust vector. Language results outlive the page. A manifest and the exact local schema select the reader before decoding. The existing [source trace](../../ARCHITECTURE_DECISIONS.md#start-with-the-operation) identifies the implementation at each boundary.

## Decisions and rejected work

| Owner | Retain and repair | Simplify, replace or remove | Evidence and consequence |
|---|---|---|---|
| 1A. Model | Immutable ordered fields plus derived name map. Rebuild on every successful restoration. | Deserialize a private, identically named two-field representation using [Serde from](https://serde.rs/container-attrs.html). Convert with the constructor. Remove both compensating rebuilds and helper. | [15 combinations](../../ARCHITECTURE_DECISIONS.md#f01--restoration-dependencies-read-only) isolate the failure. No private format parser, linear lookup fallback or earlier rejection of duplicates. |
| 1B. Registry | Separate runtime registration and explicit snapshot creation. Stable names cannot change shape inside a release bundle. | Use existing Arc, lock, bounded bincode 1.3.3 and structural preflight. Replace per-class persistence in the new generator path with a single export. Keep the scanner until an approved cache version change. | [Limit and split-import measurements](../../ARCHITECTURE_DECISIONS.md#boundary-experiment) distinguish memory from one artifact. See the binding choice below. |
| 2A. Dependencies | Preserve lockfiles and format-sensitive pins. | Replace rejected dependency selections with compatible maintained releases passing existing policy. Keep chrono and bincode behind current type/fixture tests. Remove unneeded direct dependencies with their last use. | [Stage-0 CI](../../BASELINE.md) failed. A documentation-only success does not clear it. |
| 3A–C. DB | SQLx pooling and typed binary binding, BSON projection and validated RowBinary cursor. Choose client wait cancellation plus separate finite pool and server timeouts. Validate projections on actual rows. | Delegate pool timing and shutdown to SQLx. Keep OID-qualified statement text while SQLx 0.9 keys by SQL. No eager metadata query, raw BSON scanner, COPY-over-HTTP or common base adapter. | F03 measured 414–422 ms to reuse after cancelling a 500 ms statement. F04 empty SELECT has no values to convert. An extra describe on all calls adds work without validating data. |
| 4A. Wire and scalar types | Single v2/v3 reader, v3 writer, Vec-backed record offsets, scalar page reader and writer. | Keep one implementation of lengths and limits. No new envelope, second writer, Bytes storage layer, compression or general Serde wire codec. | [Forwarding control](../../ARCHITECTURE_DECISIONS.md#forwarding-through-an-older-application) proved value retention with Serde flatten for three strings/null states. Only the FuRy edit was verified to preserve encoded payloads. |
| 4B. Rust | Typed scalar application path over the existing core. | One declarative model macro with ordinary structs, inherent-free trait implementation and a reusable codec. Use standard Option, concrete value conversions and static dispatch. No custom derive parser, dynamic reflection, generic service hierarchy or parallel field table per operation. | [Serde's data model](https://serde.rs/data-model.html) represents values. A value alone does not supply a stable external ID, nullable type of None, or scalar metadata for an empty query. |
| 4C. Python | PyO3, annotated classes, shared defaults and existing record editing. | Reuse the descriptor for general page operations. Do not add a second validation or ORM framework. | Python already owns an exact frame. Decoding through dictionaries would discard unknown entries and add copies. |
| 4D. Generation and browser | Trusted Python import and scoped WASM core. Generate plain exact TS values. | One scalar mapping table drives types and conversion. Replace regex guessing and stdout parsing in exact mode with a bounded descriptor export. Retire fallback only with legacy mode. No ts-rs, serde-wasm-bindgen or JS wire parser. | Input is runtime descriptors. Rust derives alone cannot supply them. [Current page conversion](../../fury-ts/src/page.rs) loses sub-millisecond precision. |
| 4E, 5A. Native | Go reflection once per model, C++ field tuples and RAII. Keep C ABI 1, checked cell descriptors, explicit ownership. | Canonical C headers remain authoritative. Generate packaged mirrors by copying, verify layout from both languages. No manual edits to copies, cbindgen build step, per-call model rediscovery or direct database reimplementation. | Header generation cannot express pin lifetimes or free rules. [Native transfer](../../BASELINE.md#benchmark-baseline-and-budgets) measured 81.395 vs 141.75 µs for the owned vs two-copy route. Preserve the owned path. |
| 6A–B. Delivery | Versioned installable packages, documented operations, clean consumers. | Replace independent version guesses with one release inventory. Remove implicit developer-machine paths from consumer tests. | The existing PR compatibility check covers core only. Cross-runtime agreement requires actual old consumers. |
| 7A–9A. Apps and release | Local-only Quiz and Hotlap examples. Release scope is the library, optional DB packages and generator. | Exclude hosting, password recovery services, remote registry, distributed quotas and storage reconciliation guarantees from this release. No automatic deployment. | F06/F09 remain explicit blockers for external hosting. A successful library release cannot close them. |

### F05 decision for implementation

Choose **explicit registration and export for new consumers, unchanged behavior for old calls**. The design decision is closed. [1B evidence](evidence/1B.md) covers the Rust implementation and local controls. The exact generator belongs to 4D. Keep 4,194,304 inclusive bytes per serialized snapshot on every reader and writer. It is an interoperable envelope already enforced before copying in WASM. There is no evidence for a larger universal value or a bound on live memory. One legitimate larger registry can export several independent coherent bundles, never silently shard a requested bundle. Reject an oversized bundle before publication. No eviction, partial success, automatic fallback, retry with looser limits or hidden file writes on the new path.

For the legacy native optional call, a schema or serialization failure still prevents publication, a filesystem failure permits memory publication with a diagnostic. Required persistence fails in both cases. Memory registration has no export check. Changing the optional behavior would change error and revision semantics without restoring stale clients. For new code define success separately for memory and export, with a returned error at each boundary. Scoped registries are per deployment bundle. Use one fresh registry per bundle and cap concurrent loaded bundles in the host. A deployment needing a single larger atomic artifact must submit a versioned reader-first migration. [Task 1B](tasks/1B.md) fixes the transition and exact postconditions.

### Format choice

Do not replace the record transport in this release. In [matched HTTP tests](../../ARCHITECTURE_DECISIONS.md#evidence-and-comparisons) direct JSON won the Orders median, FuRy the Quiz median. Protobuf and Avro were smaller on Orders. These results rule out using size or latency alone to mandate FuRy. Applications needing only ordinary objects may send JSON with decimal integer strings and base64 binary. Keep Protobuf, FlatBuffers, MessagePack, CBOR, Avro, Fory and Arrow as comparison controls where already available. None becomes a second production codec. Arrow/ADBC addresses analytical columns, not a required product profile. The SQL protocol stays on the driver side of the connection.

### Adding a consumer or a database

A new native SDK consumes ABI 1 and the scalar fixture corpus, maps model and lifetime conventions locally, declares supported operations in the inventory and joins install/interop CI. A direct Rust binding may bypass the ABI. A new database is a separate optional crate using its driver's query type, typed arguments and cursor. Project via PageWriter and ProjectedValue, consume row borrows synchronously, translate errors locally and test order, precision, bounds, cancellation and release. Neither extension edits core for a supported scalar. A new scalar requires an explicit wire, schema, ABI and SDK revision proposal. Avoid abstracting two driver lifecycles merely because both return bytes.
