# Compatibility and migration policy

Applies to the target release from [this plan](README.md). These are project policy choices. They do not imply that previous releases made the same promises. Baseline B is commit `615eab2df58fbcf4c04fcba597723c33d6d299fd` plus its independent fixtures. First candidate C retains that surface and adds the named entries below. Publish a machine-readable release inventory per candidate, keyed by immutable source revision and package versions. Never change an artifact in place.

## Independent version axes

| Axis | Before 1.0, including C | Stable guarantee starting at 1.0 |
|---|---|---|
| Rust crates, Python distribution, Go module, C++ headers, TS runtime, CLI | Keep B source calls, return shapes, defaults, errors, feature flags and successful data. Patch for compatible fixes, next minor for additions or an approved migration. No silent break even under 0.x. Regenerate packages together only where they depend on each other. | [Semantic Versioning](https://semver.org/spec/v2.0.0.html) per package. Compatible improvements and deprecations in minor versions. Require a major for removals, narrowed bounds, tightened accepted input, changed defaults, result/exception categories, concurrency or raised toolchain minima. Keep supported consumers throughout a major. |
| C ABI | ABI 1, additive timed-connect symbol in the PostgreSQL package. Keep names, widths, layout, status numbers, allocator and lifetime. | Add symbols only in a compatible package minor. Breaking layout, meaning or symbol changes require ABI N+1, distinct library install name and parallel artifacts. No stable Rust binary ABI. |
| Frames / cache | Read v2/v3 and write fresh v3. Registry format 1 denotes the existing untagged fixed-width bincode bytes, described outside the file. | Same through 1.x. A frame tag or cache format change requires a reader-first migration. SDK SemVer alone never selects a reader. |
| Schema / generated package | Old unqualified names work with pinned legacy bundles. New exact bundles use versioned model IDs and immutable descriptor digests. | A schema version identifies one ordered external shape. Code generator, mode, artifact digest and runtime API generation are pinned by bundle. The application version remains independent. |

Choose the next unpublished minor of each changed pre-1 package from its current released version. Use release candidates before stable tags. Follow each ecosystem's published syntax, including [Go submodule tags and major suffixes](https://go.dev/ref/mod). Record complete direct dependency ranges and locked resolution for CI and applications. Do not equate lockfile compatibility with library consumer compatibility.

## Source migration and removal

1. **C** adds alternative calls and migration examples. No removals. Migrate project-owned examples first. Keep diagnostic-only `register`, boolean cache calls, process-global TS helpers and generated number/Date classes working. Route new applications to 1B memory registration plus explicit export and 4D exact mode. Retain low-level record APIs, explicit file loading, PyO3 classes and ABI 1. Keep the existing separate PostgreSQL crate import. Do not reintroduce the old core DB import.
2. **Next compatible minor** marks the calls listed in the migration table below deprecated in docs and release notes with exact replacements. Do not add a compiler diagnostic on old consumers that treat warnings as errors without an explicit compatibility disposition. Stop generating legacy classes by default only at an approved breaking boundary. Remove the regex fallback and direct CLI regex dependency together with legacy source extraction. New exact output has no fallback from day one.
3. **First eligible removal** requires two published minor releases carrying the replacement and at least 180 days since public deprecation, whichever finishes later. Pre-1 use a separately approved minor or 1.0. Starting at 1.0 use the next eligible major only. Require zero remaining uses in shipped examples, migration fixtures, replacement coverage and owner-approved release notes. If a condition fails, move that removal to the next eligible boundary. Never ship duplicate codecs for this transition. Existing entry points delegate to shared internals.
4. Supported stable fixes apply to the latest minor of the current major. Maintain the previous major's last minor for critical compatible fixes for 12 months after successor GA. At expiry archive that build with a migration reader and instructions. No automatic extension of write support. For stored data, removal of an in-process reader also requires a verified offline conversion and an explicit retention decision. Do not delete the only recovery path.

### Migration table

| Old surface | Replacement and removal scope |
|---|---|
| Rust `register` and `register_in_memory(schema, stable)` | `insert` or `insert_stable`, explicitly handling Result. A caller relying on an incidental file must also follow the next row. |
| Rust `register_with_cache` and `register_stable_with_cache` | To publish a bundle construct a private candidate registry from a captured snapshot, apply changes, encode the selected set once, persist it in a new bundle directory and expose it only after successful publication. Existing best-effort callers must explicitly decide whether to retain a memory-only result on write failure. No automatic migration to success. |
| TS global `loadRegistry` / `decodePage` and implicit global record creation | Use the scoped registry and generated codec, release the scoped owner once. Retire global entry points only at the eligible boundary. Retain scoped low-level methods. |
| CLI legacy generated classes and Number/Date convenience accessors in those classes | Generate exact modules in a separate directory, change 64-bit arithmetic to bigint and convert time explicitly at the view boundary. Keep previously generated modules with their matched runtime until all consumers switch. Do not remove the ability to read their stored frames. |

Each row becomes eligible for deprecation only after the replacement scenario has passed on all previously supported platforms. Ship the old route only for the published migration window. Record the responsible package, deprecation date and earliest eligible removal in each inventory.

## Schema identity and exchange

Use the existing model ID on disk. For new exact deployments choose a dotted identifier such as `billing.v1.Order`. A compatible new shape still receives a fresh ID, e.g. `billing.v2.Order`. Names are case-sensitive UTF-8 bytes, with no case folding or normalization. Use ASCII dotted segments matching `[A-Za-z_][A-Za-z0-9_]*` for generated bundle IDs. Compare ordinal, external name, complete declared type and nullability. A host field rename with an unchanged wire alias leaves that shape unchanged. Application defaults belong to SDK behavior and require separate compatibility tests.

The build manifest `fury-manifest.json` is UTF-8 JSON with a deterministic field order and no paths outside the bundle. This is a new sidecar, never prefixed to frame bytes. Emit the following keys, no optional defaults.

| Key | Value and check |
|---|---|
| `manifest`, `registry_format`, `runtime_api` | integers 1, 1, 1 for exact mode. Reject other values. Runtime API 1 is the new exact-mode capability, independent of ABI 1. |
| `generator`, `mode`, `runtime` | exact CLI package version, string `exact`, exact installed WASM package version from the release inventory. CLI embeds its matched runtime version at build time. |
| `read_wire`, `write_wire` | integer list [2,3], integer 3. Check both the advertised writer and each received frame. |
| `registry_sha256` | Lowercase 64-hex digest over exactly the selected `.fury_registry.bin` bytes. Hash with an established library. Compare against the expected bundle digest embedded in generated code before constructing the scoped registry. |
| `models` | Array sorted by ID. Each entry has string `id`, `descriptor_sha256` over `SchemaRegistry::encode_schemas([model])`, and `module` relative TS file name. Forbid duplicates, traversal and collisions. |
| `files` | Sorted list of objects with `path` and `sha256` over each generated TS file and registry, excluding the manifest itself. Verify at packaging. Store the manifest digest in release inventory, outside this file. |

Bundle names and digests are compatibility identifiers. Authentic distribution and transport are separate responsibilities. No self-referential hashes. Build all outputs privately and publish only a complete new version directory. Use a single publisher per destination. Leave the prior directory untouched. Old raw files keep their out-of-band model association. Never guess a model from matching field names.

**New transport profile.** Bind the endpoint or file index to the tuple `(model_id, descriptor_sha256, wire)`. For HTTP a new route accepts exactly one `Fury-Model`, `Fury-Descriptor` and `Fury-Wire` request header with the above values, returns the selected tuple in the same response headers, and varies caches on all three. Expose those headers to allowed browser origins when needed. Missing/malformed input gives 400, an unsupported requested tuple gives 406 before a body is produced. Check the returned tuple against the requested one before decoding. The SDK has no HTTP stack. The host enforces body limits before buffering. Stored batches keep the tuple beside length and content digest. Raw historical endpoints remain pinned to their old model and reader. No silent fallback.

| Producer / consumer | Action |
|---|---|
| Old / old | Keep pinned legacy route, package and fixtures. |
| Old / new | Explicit legacy adapter at application configuration selects the archived descriptor. Read v2 or v3. Reject an unknown origin without a descriptor. |
| New / old | Keep serving the old route with the old projection and v3 to a v3-capable client. For v2-only consumers retain the old service until migrated. Do not add a v2 writer. |
| New / new | Exact tuple match or refuse before decode. Support a previous model by an explicit projection bound to its old route or requested tuple, with no implicit reinterpretation. |

**Evolution rules.** A new nullable field or reordering can cross-read by name only after the bidirectional fixture passes. Missing nullable fields materialize as the documented nullable default. Explicit null and empty are different. Unknown payload preservation is required on supported frame edits only. Adding a required field, changing a wire name, kind, signedness, units, time precision, nullability, removing a field or reusing its name for a new meaning requires explicit conversion. Never reuse enum discriminants or alter bincode ordering in format 1. Reject unknown schema tags during preflight. Existing duplicate frame entries use the last valid occurrence. Canonical new writers emit one per supplied field. Duplicate schema declarations are errors at validation.

**Data migration.** Inventory counts, schema IDs and digests. Freeze originals read-only, save both release bundles and checkpoint offsets. Install readers before any new writer. Convert to new files in bounded batches under a new ID with a documented total mapping. Reject unrepresentable rows into a failure report, never skip them. Re-read with the target reader, compare ordered logical values, null/presence states, unknown bytes where promised and counts. Require zero unexplained differences, zero failed rows and a rollback drill. Switch a version pointer only after complete verification. Keep serving the old route. If a check fails, keep or restore the old pointer and old writer. After new writes start, freeze writes and replay a tested reverse mapping or keep the new reader active until reconciliation. No destructive in-place downgrade.

## Automated compatibility gates

* On each affected change compare C with the immediate base and last supported release. Until releases exist use B. Archive consumer manifests, headers, public call examples, generated files and byte fixtures, not a second production implementation. Test the lowest supported and newest supported runtime for each package. Record explicit skips as gaps.
* Rust semver checks across public crates, exact external compilation with minimal features and optional drivers, Python wheel stubs and runtime calls, Go module consumer with tags, C++20 consumer, C layout/symbol checks and previously built dynamic client where shared linking is offered, generated TS checked by tsc plus Node and a real browser. Test old callers against new providers. New-only symbols on old libraries must fail installation or linkage. Never call a missing symbol after a version-only ABI check.
* Test v2 fixtures → C, B v3 → C, C v3 → B, C → C, cached registry B ↔ C and mismatched descriptors/tuple rejection. Include old generated classes on new compatible runtime. Pin incompatible bundles separately. Run dependency updates in isolated commits, diff lock graphs, audit all affected ecosystems, execute the same consumer/data matrix and compare release builds. Roll back by selecting the prior immutable package set, subject to security disposition.
* A failed mandatory gate blocks release. Document exceptions with exact scope, reason, evidence, responsible owner and expiry. Never infer a pass from skipped jobs or the expired stage-0 exception. See [6B](tasks/6B.md) and [9A](tasks/9A.md).
