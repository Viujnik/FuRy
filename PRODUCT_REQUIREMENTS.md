# FuRy product requirements

This is the normative project reference for the readiness programme. It covers libraries, optional integrations and consumers of a versioned release. The [SDK contract](SDK_CONTRACT.md) supplies the language scenarios and [baseline](BASELINE.md) records observations at `615eab2`. [Architecture decisions](ARCHITECTURE_DECISIONS.md) explain implementation choices. A proposal may use any internal representation, language, driver or third-party implementation that meets these outcomes and the compatibility obligations to existing users.

The [design](docs/readiness/TARGET_ARCHITECTURE.md) selects the next release profile. The [task index](docs/readiness/README.md) binds decisions to acceptance, the [migration policy](docs/readiness/COMPATIBILITY.md) defines supported transitions and [routing](docs/readiness/TRACEABILITY.md) assigns responsibility for all source rows.

## Scope and interpretation

A record is one model instance. A page is an ordered, bounded sequence of records. A profile identifies operations, types, language, optional adapter and supported versions. **M** is mandatory for each named release profile. **R** is a recommendation with a documented trade-off for deviations. **U** requires an owner decision or missing evidence before making the promise. **N/A** is excluded for the named scope with a recorded reason. These designations are distinct from a test result. An experimental implementation cannot by itself promote a profile to supported.

* Required targets cover Rust, Python, Go, C++ and TypeScript scalar records, bounded backend page production and consumption, and bounded browser consumption. The PostgreSQL extension is independently selectable for the four backend languages. A consumer must be able to use records without a running database, web framework or ORM.
* Browser database access, browser page production, a shared collection/edit guarantee, nested resolution, additional bindings and production hosting are N/A for this library release. Keep documented existing edits and collection extensions compatible. MongoDB and ClickHouse are experimental Rust integrations with their own contract tests. Future deployment and regulated profiles remain U until selected.
* Subsequent evidence records carry requirement ID, exact audit source/id where applicable, profile, tested revision, environment, commands, oracle, result, artifact and residual risk. Reopen applicability when scope changes. A passed scenario alone cannot establish compliance.

## Requirements and acceptance

The SDK column references SDK-01 through SDK-12. Stage numbers refer to the production-readiness roadmap. The audit column gives anchors into the complete index below. Product-specific requirements can originate in the SDK contract even where no external clause mandates them.

| ID / force | Required observable outcome | Release acceptance and evidence | SDK / stage | Audit anchor |
|---|---|---|---|---|
| P01 M | Declare a reusable model with stable external names, aliases, field types and nullability. A valid restored model must resolve every unique field at its declared position. | Reorder fields, round-trip directly and through registry/cache, look up all fields and one absent name, reject invalid declarations at the documented validation boundary. Test F01 and F05 separately. | 01,02,09 / 1 | CWE-5.1/CWE-440 |
| P02 M | Preserve signed and unsigned 8/16/32/64-bit integers, f32/f64, booleans, Unicode text, bytes, UUID, civil date and timestamp at declared precision. Define canonical conversions and any intentionally lossy convenience API. | Independent fixtures at width limits, out-of-range rejection, non-ASCII, binary zeros, positive and negative microseconds, explicit floating point special-value policy. Test absent, explicit null, empty and present separately in exact APIs. Cross-read between every participating writer/reader. | 02,05 / 4 | CWE-5.1/CWE-681 |
| P03 M | Decode one record and exchange ordered pages. A failing high-level operation returns an error without publishing partial output. A streaming interface must specify the lifetime of prior items. | Empty, one, limit, limit+1, malformed and truncated last row. Compare order and values. Check row, byte, aggregate value, field and depth budgets, including exact boundaries. | 02,03,07 / 3–4 | CWE-5.1/CWE-400, CWE-770 |
| P04 M where offered | An encoded edit preserves other fields, including compatible unknown data, and leaves the previous finished record readable on rejection. Materializing and re-encoding has a separate contract. | Old/new reader with extra fields, grow/shrink, invalid type and budget failure, byte comparison after rejection. For collections specify ordering, key equality, duplicate keys and nesting before promotion. | 04,05 / 4 | CWE-5.1/CWE-440 |
| P05 M | A backend query binds typed arguments and nulls, exposes cardinality, ordered results, bounds, and an affected-row count. Caller chooses a stable order and database work bound. | Identical SQL and values in all enabled SDKs. Zero, one and several matches for exactly-one, ordered many vs page, alias and type checks with zero and one row, typed null, driver errors and oversize. Publish empty-projection policy (F04). | 03,05,07,08 / 3 | SQLx-0.9.0/statement-cache, MongoDB-3.10.2/limit, ClickHouse-0.14.2/cursor |
| P06 M | Document cancellation, deadlines, cleanup, concurrency and shutdown, including when a server operation ends and a pool slot becomes reusable. | Cancel before acquisition and during a query, observe caller, server and next query independently with a one-slot pool. Test close with work in flight and resource recovery on failure. Approve deployment-specific deadlines first (F03). | 06–08 / 3,5 | PyO3-async-0.29.0/cancel |
| P07 M | Every exported operation has one specified ownership model. Returned owning values survive producer release. Borrows end before mutation or release. Prevent double release, invalid native layouts and unwinding across unsupported boundaries. | Document allocator, pointer validity, lifetime, permitted overlap, thread model and cleanup on every exit. Exercise native consumers, error paths, layout/version checks, race and applicable memory tools. Record tool coverage and unsupported paths. | 06,07,09 / 5 | Go-1.25.3/pin, PyO3-0.29.0/bytes, Rust-std-1.94.1/slice |
| P08 M | Publish exact public signatures per language and feature before changing each operation. Include receiver, generics, bounds, runtime constraints, defaults, conversions, sync/async behavior, result shape, ownership, errors and postconditions. | Compile/type-check documented calls and invalid-type cases where expressible. Exercise runtime rejections. Compare categories for invalid data/type, schema, limit, cardinality, lifecycle and database errors. Ensure diagnostic context excludes confidential data. | 01,05–10 / 1,3–6 | Rust-API-Guidelines/C-FAILURE, CWE-5.1/CWE-209 |
| P09 M | Preserve promised readers and consumers. Currently v2/v3 read, v3 write, historical cache shape, C ABI 1, existing SDK calls and generated clients are migration constraints. | Test old/new reader pairs for compatible inputs, canonical byte fixtures, old cache and installed clients, native header/library and registry/generator/runtime combinations. Reject incompatible pairings before exchange where required. Readers first, matched rollback set, owner approval before any break (F07). | 02,09,12 / 1,4–6 | Rust-Reference-1.94.1/repr-C |
| P10 M | Ordinary application code uses native models, results and errors. Keep low-level conversions and per-call temporary cleanup inside the SDK. | Run equivalent declare/encode/decode/page/query examples. Record setup commands, declarations, calls, conversions and releases against Python and each previous SDK. Zero hand-built ABI cells, manual wire parsing or internal WASM record accesses on standard paths. Explain idiomatic long-lived cleanup. | 01,06,10,12 / 4–6 | Rust-API-Guidelines/C-EXAMPLE |
| P11 M | Bound untrusted input before expensive conversion, check lengths and arithmetic, validate declared types and supported versions. Separate trusted model generation from data ingestion. Maintain isolation across registries. | Test documented bounded entry points, invalid inputs, limit rollback, mismatched model sets, resource accounting and generated-output conflicts. For HTTP, set transport bounds before buffering. Require authenticated peer verification for the selected remote DB deployment. | 03,05–09 / 1,3–5 | js-sys-0.3.103/copy, CWE-5.1/CWE-295, CWE-502 |
| P12 M | Independently install or omit optional integrations. A new source or language must express its projection, conversions and lifecycle without obligating unrelated consumers to install its driver. | Build core and enabled combinations, compare dependency graphs, exchange existing fixtures through the new consumer. Record adapter-specific capabilities and reject unsupported mappings explicitly. | 01,08,09,12 / 3,4,6 | NIST/PO.3.1 |
| P13 M | Measure complete equivalent operations, including client materialization and resource use. Meet agreed service limits in the deployment profile. | Match values, semantics, rows, payloads, concurrency, machine and optimized builds. Preserve raw runs, variability, p50/p95/p99, throughput, bytes, copies, allocations, process and runtime memory, errors and sustained growth. Report cold/warm paths separately where relevant. | 11 / 3–5,8 | ATAM-2000/step-3, ATAM-METHOD/A1 |
| P14 M | Supply reproducible, versioned packages and compatibility information for every supported platform. Document prerequisites, defaults, limits, failure behavior, deprecation and recovery. | Clean-install base and optional packages on declared minima and CI targets, run consumers, verify lockfiles, artifact identity, provenance, dependency inventory and advisory dispositions (F02, F08). Attach CI by commit. | 07,09–12 / 2,6 | RustSec/lock, OSV-PyPI/pinned, OSV-npm/pinned, NIST/PW.6.1 |
| P15 M | A release decision is auditable at operation and version level. Keep independent regression oracles alongside integration tests. | Record a failing regression before a fix where feasible, run scoped and cross-language checks, inspect diff, retain outstanding risks and named exceptions. Require successful project checks on develop. The stage-0 exception expired with its specific baseline. | 01–12 / all,9 | High-Assurance-Rust/oracle, NIST/PO.3.1 |
| P16 U then M if deployed | Service owner selects deployment boundary, authorization, session lifetime, logging, transport, storage quota and recovery guarantees. | Per included application, map selected ASVS rows, exercise approved user flows, file/DB consistency on failures, shared-file retention, recovery interval and resource ceilings (F06, F09). | 03,05,06,08,10 / 7 | ASVS-5.0.0/2.3.3, 5.2.4, 7.3.1 |
| P17 R | Prefer existing language and driver behavior and small composable integrations when equivalent. Require reasons for maintaining custom code or accepting an extra runtime. | Compare end-user workflows, compatibility, maintenance surface, copied bytes and tests in the decision record. Revisit when evidence or adoption changes. | 10–12 / 1–8 | Rust-API-Guidelines/C-CUSTOM-TYPE, ATAM-2000/step-5 |

### Fixed baselines and release scope

The [SDK matrix](SDK_CONTRACT.md#stage-0-capability-baseline) defines observed vs target combinations. Existing default limits include 16 MiB per frame and bounded page, 4,096 fields, 100,000 items and aggregate values per frame, depth 16, and a 4 MiB registry cache. Each interface names its own additional bounds. Keep transport limits, query limits and product budgets separate. Preserve declared Rust 1.94.1 build baseline, Go 1.22 declaration and C++20 requirement. See [platform evidence](BASELINE.md#supported-scope-and-prerequisites) for tested versions and unverified minima.

Use tasks 1B, 3A–B, 4A–E, 6A, 7A and 8A for the selected cache, timeout, empty projection, client precision, packaging, example and engineering regression policies. Deployment-specific service objectives and external hosting remain outside this release. Future U decisions belong to the product owner with the relevant component maintainer. Stage 9 requires all applicable mandatory outcomes demonstrated or an explicit scoped disposition with owner and review date. Local timings set no service objective.

## Normative sources and traceability

The immutable audit of 21–22 December 2026 identifies each position by `(source, id)`. The original MATRIX.csv SHA-256 is `bd286f25889f2fc25ce0d0c312baf28d30654f41de9aed7c80af19640ecb243e`. The index below preserves every key, historical applicability and result, and assigns a review destination. The linked criterion, location, edition, rationale, evidence and residual risk are retrieved by that pair in the retained matrix. Preserve original rows and append later decisions to the evidence record. A review destination is not automatic adoption of a standard.

* The [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/checklist.html) and [ANSSI guide](https://anssi-fr.github.io/rust-guide/) inform R decisions. Language validity, ownership and driver obligations underpin the specific mandatory outcomes. Evaluate the exact toolchain and driver versions in the index.
* [NIST SSDF 1.1](https://csrc.nist.gov/pubs/sp/800/218/final) informs delivery practices. Organizational tasks need organizational evidence. [OWASP ASVS 5.0.0](https://owasp.org/www-project-application-security-verification-standard/) applies to selected services. Its individual audit results retain their original scenario scope. [CWE](https://cwe.mitre.org/data/definitions/440.html) is a classification aid. [ATAM](https://www.sei.cmu.edu/library/the-architecture-tradeoff-analysis-method/) guides quality trade-offs and needs stakeholder priorities.
* [NASA-STD-8739.8](https://standards.nasa.gov/standard/NASA/NASA-STD-87398) remains U pending mission classification, tailoring and independent assurance. [ISO/IEC 25010:2023](https://www.iso.org/standard/78176.html) remains U pending full licensed text and scope. No conformance level or certification is asserted.
* Historical YES totals 336 (76 PASS, 28 FAIL, 232 NOT TESTED). NO totals 237 N/A. UNDECIDED totals 1,430 (582 BLOCKED and 848 NOT TESTED). A later pass on a single regression does not change those totals. Each index group inherits the source and status shown. For NO retain the original exclusion reason, for UNDECIDED resolve prerequisites first. For YES use the linked acceptance tests plus the original criterion before closing a row. A recommendation needs a recorded rationale if declined.

## Complete audit key index

Each row lists up to 16 IDs for the named source. Review destinations route the original criteria to the requirement owner. Classification-only and unresolved rows require triage before use.

| Source | Applies | Audit result | Review | IDs |
|---|---|---|---|---|
| ANSSI-Rust-Guide | NO | N/A | P07 P17 | MEM-MUT-REC-RC, FFI-SAFEWRAPPING, FFI-PFTYPE, FFI-MARKEDFUNPTR, FFI-CKFUNPTR, FFI-R-OPAQUE, FFI-MEM-WRAPPING, MEM-MANUALLYDROP |
| ANSSI-Rust-Guide | NO | N/A | P17 | LANG-SYNC-TRAITS, LANG-DROP, LANG-DROP-NO-PANIC, LANG-DROP-NO-CYCLE |
| ANSSI-Rust-Guide | UNDECIDED | BLOCKED | P14 P17 | DENV-TIERS, DENV-AUTOFIX, LIBS-VETTING-DIRECT, LIBS-VETTING-TRANSITIVE, LIBS-OUTDATED, LIBS-UNSAFE |
| ANSSI-Rust-Guide | YES | FAIL | P07 P17 | MEM-FORGET-LINT |
| ANSSI-Rust-Guide | YES | NOT TESTED | P07 P17 | FFI-TCONS, FFI-AUTOMATE, FFI-CKNONROBUST, FFI-CK-PTR-VALID, FFI-CK-INPUT-REF-VALID, FFI-CK-REF-MODEL, FFI-MEM-OWNER, FFI-NOPANIC, UNSAFE-NOUB, MEM-NO-LEAK, MEM-LEAK, MEM-INTOFROMRAWALWAYS, MEM-INTOFROMRAWONLY |
| ANSSI-Rust-Guide | YES | NOT TESTED | P14 P17 | DENV-LINTER |
| ANSSI-Rust-Guide | YES | NOT TESTED | P17 | LANG-ERRWRAP, LANG-LIMIT-PANIC, LANG-LIMIT-PANIC-SRC, LANG-ARRINDEXING, LANG-ARITH, LANG-NAMING, LANG-CMP-INV, LANG-DROP-SEC, LANG-UNSAFE, LANG-UNSAFE-ENCP |
| ANSSI-Rust-Guide | YES | PASS | P07 P17 | FFI-CTYPE, FFI-CKINRUST, FFI-INPUT-PTR, FFI-NOENUM, FFI-C-OPAQUE, FFI-MEM-NODROP, FFI-CAPI, MEM-FORGET, MEM-NORAWPOINTER, MEM-UNINIT |
| ANSSI-Rust-Guide | YES | PASS | P14 P17 | DENV-STABLE, DENV-CARGO-LOCK, DENV-CARGO-OPTS, DENV-CARGO-ENVVARS, DENV-FORMAT, LIBS-AUDIT |
| ANSSI-Rust-Guide | YES | PASS | P17 | LANG-CMP-DEFAULTS, LANG-CMP-DERIVE |
| ASVS-5.0.0 | NO | N/A | P16 | 1.2.6, 1.2.7, 1.2.8, 1.2.10, 1.3.1, 1.3.4, 1.3.8, 1.3.9, 1.3.11, 2.3.5, 3.5.5, 4.3.1, 4.3.2, 4.4.1, 4.4.2, 4.4.3 |
| ASVS-5.0.0 | NO | N/A | P16 | 4.4.4, 5.2.3, 5.2.5, 5.2.6, 6.2.3, 6.4.1, 6.4.4, 6.5.7, 6.5.8, 6.6.1, 6.6.2, 6.6.3, 6.6.4, 6.7.1, 6.7.2, 6.8.1 |
| ASVS-5.0.0 | NO | N/A | P16 | 6.8.3, 7.4.3, 7.5.1, 8.4.1, 9.1.1, 9.1.2, 9.1.3, 9.2.1, 9.2.2, 9.2.3, 9.2.4, 10.1.1, 10.1.2, 10.2.1, 10.2.2, 10.2.3 |
| ASVS-5.0.0 | NO | N/A | P16 | 10.3.1, 10.3.2, 10.3.3, 10.3.4, 10.3.5, 10.4.1, 10.4.2, 10.4.3, 10.4.4, 10.4.5, 10.4.6, 10.4.7, 10.4.8, 10.4.9, 10.4.10, 10.4.11 |
| ASVS-5.0.0 | NO | N/A | P16 | 10.4.12, 10.4.13, 10.4.14, 10.4.15, 10.4.16, 10.5.1, 10.5.2, 10.5.3, 10.5.4, 10.5.5, 10.6.1, 10.6.2, 10.7.1, 10.7.2, 10.7.3, 12.1.3 |
| ASVS-5.0.0 | NO | N/A | P16 | 17.1.1, 17.1.2, 17.2.1, 17.2.2, 17.2.3, 17.2.4, 17.2.5, 17.2.6, 17.2.7, 17.2.8, 17.3.1, 17.3.2 |
| ASVS-5.0.0 | UNDECIDED | BLOCKED | P16 | 2.1.1, 2.1.2, 2.1.3, 3.1.1, 3.5.4, 4.1.3, 4.2.1, 6.1.1, 6.1.2, 6.1.3, 6.2.11, 6.3.1, 7.1.1, 7.1.2, 7.1.3, 7.3.2 |
| ASVS-5.0.0 | UNDECIDED | BLOCKED | P16 | 8.1.1, 8.1.2, 8.1.3, 8.1.4, 11.1.1, 11.1.2, 11.1.3, 11.1.4, 11.7.1, 12.1.1, 12.1.2, 12.1.4, 12.1.5, 12.2.1, 12.2.2, 12.3.1 |
| ASVS-5.0.0 | UNDECIDED | BLOCKED | P16 | 12.3.2, 12.3.3, 12.3.4, 12.3.5, 13.1.1, 13.1.2, 13.1.3, 13.1.4, 13.3.1, 13.3.2, 13.3.3, 13.3.4, 14.1.1, 14.1.2, 15.1.1, 15.1.2 |
| ASVS-5.0.0 | UNDECIDED | BLOCKED | P16 | 15.1.3, 15.1.4, 15.1.5, 16.1.1, 16.2.2, 16.2.4 |
| ASVS-5.0.0 | YES | FAIL | P16 | 2.3.3, 3.3.1, 3.3.3, 3.4.3, 3.4.6, 3.4.7, 3.4.8, 5.2.4, 6.2.2, 6.2.4, 6.2.12, 6.3.3, 6.3.5, 6.4.3, 7.2.4, 7.3.1 |
| ASVS-5.0.0 | YES | FAIL | P16 | 7.5.2, 16.3.1 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 1.1.1, 1.1.2, 1.2.1, 1.2.3, 1.2.4, 1.2.5, 1.2.9, 1.3.2, 1.3.3, 1.3.5, 1.3.7, 1.3.10, 1.3.12, 1.4.1, 1.4.2, 1.4.3 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 1.5.1, 1.5.2, 1.5.3, 2.2.1, 2.2.3, 2.3.1, 2.3.2, 2.3.4, 2.4.1, 2.4.2, 3.2.1, 3.2.2, 3.2.3, 3.4.1, 3.4.2, 3.4.4 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 3.4.5, 3.5.1, 3.5.2, 3.5.3, 3.5.7, 3.5.8, 3.6.1, 3.7.1, 3.7.3, 3.7.4, 3.7.5, 4.1.1, 4.1.2, 4.1.4, 4.1.5, 4.2.2 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 4.2.3, 4.2.4, 4.2.5, 5.1.1, 5.2.1, 5.2.2, 5.3.1, 5.4.3, 6.2.7, 6.2.10, 6.3.2, 6.3.4, 6.3.7, 6.3.8, 6.4.5, 6.4.6 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 6.5.1, 6.5.2, 6.5.3, 6.5.4, 6.5.5, 6.5.6, 6.8.2, 6.8.4, 7.4.2, 7.4.4, 7.4.5, 7.5.3, 7.6.1, 7.6.2, 8.2.1, 8.2.2 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 8.2.3, 8.2.4, 8.3.2, 8.3.3, 8.4.2, 11.2.1, 11.2.2, 11.2.3, 11.2.4, 11.2.5, 11.3.1, 11.3.2, 11.3.3, 11.3.4, 11.3.5, 11.4.1 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 11.4.2, 11.4.3, 11.4.4, 11.5.1, 11.5.2, 11.6.1, 11.6.2, 11.7.2, 13.2.1, 13.2.2, 13.2.3, 13.2.4, 13.2.5, 13.2.6, 13.4.1, 13.4.2 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 13.4.3, 13.4.4, 13.4.5, 13.4.6, 13.4.7, 14.2.1, 14.2.2, 14.2.3, 14.2.4, 14.2.5, 14.2.6, 14.2.7, 14.2.8, 14.3.1, 14.3.3, 15.2.1 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 15.2.2, 15.2.3, 15.2.4, 15.2.5, 15.3.2, 15.3.4, 15.3.5, 15.3.6, 15.3.7, 15.4.1, 15.4.2, 15.4.3, 15.4.4, 16.2.1, 16.2.3, 16.2.5 |
| ASVS-5.0.0 | YES | NOT TESTED | P16 | 16.3.2, 16.3.3, 16.3.4, 16.4.1, 16.4.2, 16.4.3, 16.5.2, 16.5.3, 16.5.4 |
| ASVS-5.0.0 | YES | PASS | P16 | 1.2.2, 1.3.6, 2.2.2, 3.3.2, 3.3.4, 3.3.5, 3.5.6, 3.7.2, 5.3.2, 5.3.3, 5.4.1, 5.4.2, 6.2.1, 6.2.5, 6.2.6, 6.2.8 |
| ASVS-5.0.0 | YES | PASS | P16 | 6.2.9, 6.3.6, 6.4.2, 7.2.1, 7.2.2, 7.2.3, 7.4.1, 8.3.1, 14.3.2, 15.3.1, 15.3.3, 16.5.1 |
| ATAM-2000 | UNDECIDED | BLOCKED | P13 P17 | step-1, step-2, step-7, step-8, step-9 |
| ATAM-2000 | YES | PASS | P13 P17 | step-3, step-4, step-5, step-6 |
| ATAM-METHOD | UNDECIDED | BLOCKED | P13 P17 | A1, A5 |
| ATAM-METHOD | YES | PASS | P13 P17 | A2, A3, A4 |
| CWE-5.1 | NO | N/A | P11 | CWE-102, CWE-103, CWE-1037, CWE-1039, CWE-104, CWE-105, CWE-106, CWE-107, CWE-108, CWE-109, CWE-11, CWE-110, CWE-111, CWE-1174, CWE-1187, CWE-1189 |
| CWE-5.1 | NO | N/A | P11 | CWE-1190, CWE-1192, CWE-1193, CWE-12, CWE-1209, CWE-1222, CWE-1223, CWE-1224, CWE-1239, CWE-1244, CWE-1245, CWE-1246, CWE-1247, CWE-1251, CWE-1252, CWE-1257 |
| CWE-5.1 | NO | N/A | P11 | CWE-1260, CWE-1298, CWE-13, CWE-1310, CWE-1314, CWE-1319, CWE-132, CWE-1320, CWE-1323, CWE-1324, CWE-1332, CWE-1351, CWE-1384, CWE-1423, CWE-1427, CWE-1429 |
| CWE-5.1 | NO | N/A | P11 | CWE-1431, CWE-1461, CWE-1476, CWE-216, CWE-217, CWE-218, CWE-225, CWE-245, CWE-246, CWE-247, CWE-249, CWE-292, CWE-365, CWE-373, CWE-377, CWE-382 |
| CWE-5.1 | NO | N/A | P11 | CWE-383, CWE-391, CWE-423, CWE-443, CWE-458, CWE-473, CWE-5, CWE-516, CWE-533, CWE-534, CWE-536, CWE-537, CWE-542, CWE-545, CWE-554, CWE-555 |
| CWE-5.1 | NO | N/A | P11 | CWE-556, CWE-574, CWE-575, CWE-576, CWE-577, CWE-578, CWE-579, CWE-592, CWE-594, CWE-596, CWE-6, CWE-600, CWE-608, CWE-613, CWE-616, CWE-618 |
| CWE-5.1 | NO | N/A | P11 | CWE-623, CWE-643, CWE-7, CWE-71, CWE-769, CWE-8, CWE-9, CWE-90, CWE-92, CWE-925, CWE-926, CWE-927, CWE-98 |
| CWE-5.1 | UNDECIDED | BLOCKED | P11 | CWE-614 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1007, CWE-1021, CWE-1022, CWE-1023, CWE-1024, CWE-1025, CWE-1038, CWE-1041, CWE-1042, CWE-1043, CWE-1044, CWE-1045, CWE-1046, CWE-1047, CWE-1048, CWE-1049 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1050, CWE-1051, CWE-1052, CWE-1053, CWE-1054, CWE-1055, CWE-1056, CWE-1057, CWE-1058, CWE-1059, CWE-1060, CWE-1061, CWE-1062, CWE-1063, CWE-1064, CWE-1065 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1066, CWE-1067, CWE-1068, CWE-1069, CWE-1070, CWE-1071, CWE-1072, CWE-1073, CWE-1074, CWE-1075, CWE-1076, CWE-1077, CWE-1078, CWE-1079, CWE-1080, CWE-1082 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1083, CWE-1084, CWE-1085, CWE-1086, CWE-1087, CWE-1088, CWE-1089, CWE-1090, CWE-1091, CWE-1092, CWE-1093, CWE-1094, CWE-1095, CWE-1096, CWE-1097, CWE-1098 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1099, CWE-1100, CWE-1101, CWE-1102, CWE-1103, CWE-1105, CWE-1106, CWE-1107, CWE-1108, CWE-1109, CWE-1110, CWE-1111, CWE-1112, CWE-1113, CWE-1114, CWE-1115 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1116, CWE-1117, CWE-1118, CWE-1119, CWE-112, CWE-1120, CWE-1121, CWE-1122, CWE-1123, CWE-1124, CWE-1125, CWE-1126, CWE-1127, CWE-113, CWE-114, CWE-115 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-116, CWE-1164, CWE-117, CWE-1173, CWE-1176, CWE-1177, CWE-118, CWE-1188, CWE-1191, CWE-120, CWE-1204, CWE-121, CWE-122, CWE-1220, CWE-1221, CWE-1229 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-123, CWE-1230, CWE-1231, CWE-1232, CWE-1233, CWE-1234, CWE-1235, CWE-1236, CWE-124, CWE-1240, CWE-1241, CWE-1242, CWE-1243, CWE-1248, CWE-1249, CWE-1250 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1253, CWE-1254, CWE-1255, CWE-1256, CWE-1258, CWE-1259, CWE-126, CWE-1261, CWE-1262, CWE-1263, CWE-1264, CWE-1265, CWE-1266, CWE-1267, CWE-1268, CWE-1269 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-127, CWE-1270, CWE-1271, CWE-1272, CWE-1273, CWE-1274, CWE-1276, CWE-1277, CWE-1278, CWE-1279, CWE-128, CWE-1280, CWE-1281, CWE-1282, CWE-1283, CWE-1285 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1286, CWE-1288, CWE-1289, CWE-129, CWE-1290, CWE-1291, CWE-1292, CWE-1293, CWE-1294, CWE-1295, CWE-1296, CWE-1297, CWE-1299, CWE-130, CWE-1300, CWE-1301 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1302, CWE-1303, CWE-1304, CWE-131, CWE-1311, CWE-1312, CWE-1313, CWE-1315, CWE-1316, CWE-1317, CWE-1318, CWE-1321, CWE-1322, CWE-1325, CWE-1326, CWE-1327 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1328, CWE-1329, CWE-1330, CWE-1331, CWE-1333, CWE-1334, CWE-1335, CWE-1336, CWE-1338, CWE-1339, CWE-134, CWE-1341, CWE-1342, CWE-135, CWE-1357, CWE-138 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1385, CWE-1386, CWE-1389, CWE-1390, CWE-1391, CWE-1392, CWE-1393, CWE-1394, CWE-1395, CWE-14, CWE-140, CWE-141, CWE-1419, CWE-142, CWE-1420, CWE-1421 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1422, CWE-1426, CWE-1428, CWE-143, CWE-1434, CWE-144, CWE-145, CWE-146, CWE-1462, CWE-1463, CWE-1466, CWE-1467, CWE-1469, CWE-147, CWE-1470, CWE-1471 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-1472, CWE-1473, CWE-1474, CWE-1475, CWE-1478, CWE-148, CWE-149, CWE-15, CWE-150, CWE-151, CWE-152, CWE-153, CWE-154, CWE-155, CWE-156, CWE-157 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-158, CWE-159, CWE-160, CWE-161, CWE-162, CWE-163, CWE-164, CWE-165, CWE-166, CWE-167, CWE-168, CWE-170, CWE-172, CWE-173, CWE-174, CWE-175 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-176, CWE-177, CWE-178, CWE-179, CWE-180, CWE-181, CWE-182, CWE-183, CWE-184, CWE-185, CWE-186, CWE-187, CWE-188, CWE-192, CWE-193, CWE-194 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-195, CWE-196, CWE-197, CWE-198, CWE-200, CWE-201, CWE-202, CWE-203, CWE-204, CWE-205, CWE-206, CWE-207, CWE-208, CWE-210, CWE-211, CWE-212 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-213, CWE-214, CWE-215, CWE-219, CWE-22, CWE-220, CWE-221, CWE-222, CWE-223, CWE-224, CWE-226, CWE-228, CWE-229, CWE-23, CWE-230, CWE-231 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-232, CWE-233, CWE-234, CWE-235, CWE-236, CWE-237, CWE-238, CWE-239, CWE-24, CWE-240, CWE-241, CWE-242, CWE-243, CWE-244, CWE-248, CWE-25 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-250, CWE-252, CWE-253, CWE-256, CWE-257, CWE-258, CWE-259, CWE-26, CWE-260, CWE-261, CWE-262, CWE-263, CWE-266, CWE-267, CWE-268, CWE-269 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-27, CWE-270, CWE-271, CWE-272, CWE-273, CWE-274, CWE-276, CWE-277, CWE-278, CWE-279, CWE-28, CWE-280, CWE-281, CWE-282, CWE-283, CWE-284 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-285, CWE-286, CWE-287, CWE-288, CWE-289, CWE-29, CWE-290, CWE-291, CWE-293, CWE-294, CWE-296, CWE-297, CWE-298, CWE-299, CWE-30, CWE-300 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-301, CWE-302, CWE-303, CWE-304, CWE-305, CWE-306, CWE-307, CWE-308, CWE-309, CWE-31, CWE-311, CWE-312, CWE-313, CWE-314, CWE-315, CWE-316 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-317, CWE-318, CWE-319, CWE-32, CWE-321, CWE-322, CWE-323, CWE-324, CWE-325, CWE-326, CWE-327, CWE-328, CWE-329, CWE-33, CWE-330, CWE-331 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-332, CWE-333, CWE-334, CWE-335, CWE-336, CWE-337, CWE-338, CWE-339, CWE-34, CWE-340, CWE-341, CWE-342, CWE-343, CWE-344, CWE-345, CWE-346 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-347, CWE-348, CWE-349, CWE-35, CWE-350, CWE-351, CWE-352, CWE-353, CWE-354, CWE-356, CWE-357, CWE-358, CWE-359, CWE-36, CWE-360, CWE-363 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-364, CWE-366, CWE-367, CWE-368, CWE-369, CWE-37, CWE-370, CWE-372, CWE-374, CWE-375, CWE-378, CWE-379, CWE-38, CWE-384, CWE-385, CWE-386 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-39, CWE-390, CWE-392, CWE-393, CWE-394, CWE-395, CWE-396, CWE-397, CWE-40, CWE-401, CWE-402, CWE-403, CWE-404, CWE-405, CWE-406, CWE-407 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-408, CWE-409, CWE-41, CWE-410, CWE-412, CWE-413, CWE-414, CWE-419, CWE-42, CWE-420, CWE-421, CWE-422, CWE-424, CWE-425, CWE-426, CWE-427 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-428, CWE-43, CWE-430, CWE-431, CWE-432, CWE-433, CWE-434, CWE-435, CWE-436, CWE-437, CWE-439, CWE-44, CWE-441, CWE-444, CWE-446, CWE-447 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-448, CWE-449, CWE-45, CWE-450, CWE-451, CWE-453, CWE-454, CWE-455, CWE-456, CWE-457, CWE-459, CWE-46, CWE-460, CWE-462, CWE-463, CWE-464 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-466, CWE-467, CWE-468, CWE-469, CWE-47, CWE-470, CWE-471, CWE-472, CWE-474, CWE-475, CWE-476, CWE-477, CWE-478, CWE-479, CWE-48, CWE-480 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-481, CWE-482, CWE-483, CWE-484, CWE-486, CWE-487, CWE-488, CWE-489, CWE-49, CWE-491, CWE-492, CWE-493, CWE-494, CWE-495, CWE-496, CWE-497 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-498, CWE-499, CWE-50, CWE-500, CWE-501, CWE-506, CWE-507, CWE-508, CWE-509, CWE-51, CWE-510, CWE-511, CWE-512, CWE-514, CWE-515, CWE-52 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-520, CWE-521, CWE-522, CWE-523, CWE-524, CWE-525, CWE-526, CWE-527, CWE-528, CWE-529, CWE-53, CWE-530, CWE-531, CWE-535, CWE-538, CWE-539 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-54, CWE-540, CWE-541, CWE-543, CWE-544, CWE-546, CWE-547, CWE-548, CWE-549, CWE-55, CWE-550, CWE-551, CWE-552, CWE-553, CWE-558, CWE-56 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-560, CWE-561, CWE-562, CWE-563, CWE-564, CWE-565, CWE-566, CWE-567, CWE-568, CWE-57, CWE-570, CWE-571, CWE-572, CWE-573, CWE-58, CWE-580 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-581, CWE-582, CWE-583, CWE-584, CWE-585, CWE-586, CWE-587, CWE-588, CWE-589, CWE-59, CWE-590, CWE-591, CWE-593, CWE-595, CWE-597, CWE-598 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-599, CWE-601, CWE-602, CWE-603, CWE-605, CWE-606, CWE-607, CWE-609, CWE-61, CWE-610, CWE-611, CWE-612, CWE-615, CWE-617, CWE-619, CWE-62 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-620, CWE-621, CWE-622, CWE-624, CWE-625, CWE-626, CWE-627, CWE-628, CWE-636, CWE-637, CWE-638, CWE-639, CWE-64, CWE-640, CWE-641, CWE-642 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-644, CWE-645, CWE-646, CWE-647, CWE-648, CWE-649, CWE-65, CWE-650, CWE-651, CWE-652, CWE-653, CWE-654, CWE-655, CWE-656, CWE-657, CWE-66 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-662, CWE-663, CWE-664, CWE-665, CWE-666, CWE-667, CWE-668, CWE-669, CWE-67, CWE-670, CWE-671, CWE-672, CWE-673, CWE-674, CWE-675, CWE-676 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-680, CWE-683, CWE-684, CWE-685, CWE-686, CWE-687, CWE-688, CWE-689, CWE-69, CWE-690, CWE-691, CWE-692, CWE-693, CWE-694, CWE-695, CWE-696 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-697, CWE-698, CWE-703, CWE-704, CWE-705, CWE-706, CWE-707, CWE-708, CWE-710, CWE-72, CWE-73, CWE-732, CWE-733, CWE-74, CWE-749, CWE-75 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-754, CWE-755, CWE-756, CWE-757, CWE-758, CWE-759, CWE-76, CWE-760, CWE-761, CWE-762, CWE-763, CWE-764, CWE-765, CWE-766, CWE-767, CWE-768 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-77, CWE-771, CWE-773, CWE-774, CWE-775, CWE-776, CWE-777, CWE-778, CWE-779, CWE-78, CWE-780, CWE-781, CWE-782, CWE-783, CWE-784, CWE-785 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-786, CWE-788, CWE-789, CWE-79, CWE-790, CWE-791, CWE-792, CWE-793, CWE-794, CWE-795, CWE-796, CWE-797, CWE-798, CWE-799, CWE-80, CWE-804 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-805, CWE-806, CWE-807, CWE-81, CWE-82, CWE-820, CWE-821, CWE-822, CWE-823, CWE-824, CWE-825, CWE-826, CWE-827, CWE-828, CWE-829, CWE-83 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-830, CWE-831, CWE-832, CWE-833, CWE-834, CWE-835, CWE-836, CWE-837, CWE-838, CWE-839, CWE-84, CWE-841, CWE-842, CWE-843, CWE-85, CWE-86 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-862, CWE-863, CWE-87, CWE-88, CWE-908, CWE-909, CWE-91, CWE-910, CWE-911, CWE-912, CWE-913, CWE-914, CWE-915, CWE-916, CWE-917, CWE-918 |
| CWE-5.1 | UNDECIDED | NOT TESTED | P11 | CWE-920, CWE-921, CWE-922, CWE-923, CWE-924, CWE-93, CWE-939, CWE-94, CWE-940, CWE-941, CWE-942, CWE-943, CWE-95, CWE-96, CWE-97, CWE-99 |
| CWE-5.1 | YES | FAIL | P01 P04 | CWE-440 |
| CWE-5.1 | YES | NOT TESTED | P02 | CWE-681, CWE-682 |
| CWE-5.1 | YES | NOT TESTED | P03 P11 | CWE-400, CWE-770 |
| CWE-5.1 | YES | NOT TESTED | P05 P11 | CWE-89 |
| CWE-5.1 | YES | NOT TESTED | P07 | CWE-119, CWE-125, CWE-362, CWE-415, CWE-416, CWE-772, CWE-787 |
| CWE-5.1 | YES | NOT TESTED | P11 | CWE-1284, CWE-1287, CWE-190, CWE-191, CWE-20, CWE-209, CWE-295, CWE-502, CWE-532 |
| CWE-5.1 | YES | NOT TESTED | P14 | CWE-1104 |
| CWE-5.1 | YES | NOT TESTED | P16 | CWE-1464 |
| CWE-5.1 | YES | PASS | P16 | CWE-1004, CWE-1275, CWE-1465 |
| ClickHouse-0.14.2 | YES | PASS | P05 | cursor |
| Go-1.25.3 | YES | PASS | P07 | pin |
| High-Assurance-Rust | UNDECIDED | BLOCKED | P15 | operations |
| High-Assurance-Rust | YES | NOT TESTED | P15 | threats |
| High-Assurance-Rust | YES | PASS | P15 | static-dynamic, oracle |
| ISO-preview | UNDECIDED | BLOCKED | P15 | 3.1, 3.1.1, 3.1.2, 3.1.3, 3.2, 3.2.1, 3.2.2, 3.2.3, 3.3, 3.3.1, 3.3.2, 3.4, 3.4.1, 3.4.2, 3.4.3, 3.4.4 |
| ISO25010-PRELIMINARY | UNDECIDED | BLOCKED | P15 | Q1, Q2, Q3, Q4, Q5, Q6, Q7, Q8, Q9 |
| MongoDB-3.10.2 | YES | PASS | P05 | limit |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-033, SWE-033/SA1, SWE-033/SA2, SWE-033/SA3, SWE-013, SWE-013/SA1, SWE-013/SA2, SWE-024, SWE-024/SA1, SWE-024/SA2, SWE-034, SWE-034/SA1, SWE-036, SWE-036/SA1, SWE-036/SA2, SWE-037 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-037/SA1, SWE-037/SA2, SWE-039, SWE-039/SA1, SWE-039/SA2, SWE-039/SA3, SWE-039/SA4, SWE-039/SA5, SWE-039/SA6, SWE-039/SA7, SWE-039/SA8, SWE-040, SWE-040/SA1, SWE-042, SWE-042/SA1, SWE-139 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-139/SA1, SWE-121, SWE-121/SA1, SWE-121/SA2, SWE-125, SWE-125/SA1, SWE-125/SA2, SWE-027, SWE-027/SA1, SWE-015, SWE-015/SA1, SWE-151, SWE-151/SA1, SWE-174, SWE-174/SA1, SWE-174/SA2 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-016, SWE-016/SA1, SWE-016/SA2, SWE-018, SWE-018/SA1, SWE-018/SA2, SWE-046, SWE-046/SA1, SWE-017, SWE-017/SA1, SWE-017/SA2, SWE-020, SWE-020/SA1, SWE-176, SWE-176/SA1, SWE-022 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-022/SA1, SWE-141, SWE-141/SA1, SWE-131, SWE-131/SA1, SWE-178, SWE-178/SA1, SWE-179, SWE-179/SA1, SWE-205, SWE-205/SA1, SWE-205/SA2, SWE-205/SA3, SWE-205/SA4, SWE-205/SA5, SWE-023 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-023/SA1, SWE-134, SWE-134/SA1, SWE-134/SA2, SWE-134/SA3, SWE-134/SA4, SWE-134/SA5, SWE-219, SWE-219/SA1, SWE-220, SWE-220/SA1, SWE-146, SWE-146/SA1, SWE-206, SWE-206/SA1, SWE-032 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-032/SA1, SWE-032/SA2, SWE-032/SA3, SWE-147, SWE-147/SA1, SWE-148, SWE-148/SA1, SWE-156, SWE-156/SA1, SWE-154, SWE-154/SA1, SWE-157, SWE-157/SA1, SWE-159, SWE-159/SA1, SWE-159/SA2 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-207, SWE-207/SA1, SWE-185, SWE-185/SA1, SWE-210, SWE-210/SA1, SWE-052, SWE-052/SA1, SWE-052/SA2, SWE-050, SWE-050/SA1, SWE-051, SWE-051/SA1, SWE-184, SWE-184/SA1, SWE-053 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-053/SA1, SWE-054, SWE-054/SA1, SWE-055, SWE-055/SA1, SWE-057, SWE-057/SA1, SWE-057/SA2, SWE-143, SWE-143/SA1, SWE-058, SWE-058/SA1, SWE-058/SA2, SWE-058/SA3, SWE-058/SA4, SWE-058/SA5 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-060, SWE-060/SA1, SWE-060/SA2, SWE-061, SWE-061/SA1, SWE-135, SWE-135/SA1, SWE-135/SA2, SWE-135/SA3, SWE-135/SA4, SWE-135/SA5, SWE-062, SWE-062/SA1, SWE-062/SA2, SWE-186, SWE-186/SA1 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-063, SWE-063/SA1, SWE-063/SA2, SWE-136, SWE-136/SA1, SWE-065a, SWE-065a/SA1, SWE-065a/SA2, SWE-065b, SWE-065b/SA1, SWE-065b/SA2, SWE-065c, SWE-065c/SA1, SWE-065c/SA2, SWE-065c/SA3, SWE-065d |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-065d/SA1, SWE-065d/SA2, SWE-065d/SA3, SWE-065d/SA4, SWE-066, SWE-066/SA1, SWE-066/SA2, SWE-066/SA3, SWE-187, SWE-187/SA1, SWE-187/SA2, SWE-068, SWE-068/SA1, SWE-068/SA2, SWE-068/SA3, SWE-070 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-070/SA1, SWE-071, SWE-071/SA1, SWE-073, SWE-073/SA1, SWE-189, SWE-189/SA1, SWE-190, SWE-190/SA1, SWE-190/SA2, SWE-190/SA3, SWE-191, SWE-191/SA1, SWE-191/SA2, SWE-191/SA3, SWE-191/SA4 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-192, SWE-192/SA1, SWE-193, SWE-193/SA1, SWE-193/SA2, SWE-193/SA3, SWE-211, SWE-211/SA1, SWE-075, SWE-075/SA1, SWE-075/SA2, SWE-077, SWE-077/SA1, SWE-077/SA2, SWE-194, SWE-194/SA1 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-194/SA2, SWE-194/SA3, SWE-194/SA4, SWE-194/SA5, SWE-195, SWE-195/SA1, SWE-196, SWE-196/SA1, SWE-196/SA2, SWE-196/SA3, SWE-079, SWE-079/SA1, SWE-080, SWE-080/SA1, SWE-080/SA2, SWE-080/SA3 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-081, SWE-081/SA1, SWE-081/SA2, SWE-082, SWE-082/SA1, SWE-082/SA2, SWE-083, SWE-083/SA1, SWE-084, SWE-084/SA1, SWE-085, SWE-085/SA1, SWE-085/SA2, SWE-045, SWE-045/SA1, SWE-086 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-086/SA1, SWE-086/SA2, SWE-087, SWE-087/SA1, SWE-087/SA2, SWE-087/SA3, SWE-087/SA4, SWE-087/SA5, SWE-088, SWE-088/SA1, SWE-088/SA2, SWE-088/SA3, SWE-089, SWE-089/SA1, SWE-090, SWE-090/SA1 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-090/SA2, SWE-090/SA3, SWE-093, SWE-093/SA1, SWE-093/SA2, SWE-094, SWE-094/SA1, SWE-199, SWE-199/SA1, SWE-199/SA2, SWE-200, SWE-200/SA1, SWE-200/SA2, SWE-201, SWE-201/SA1, SWE-201/SA2 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-202, SWE-202/SA1, SWE-202/SA2, SWE-202/SA3, SWE-202/SA4, SWE-203, SWE-203/SA1, SWE-203/SA2, SWE-204, SWE-204/SA1, SWE-204/SA2, SWE-204/SA3, SWE-204/SA4, 4.4.2.1, 4.4.2.2, 4.4.2.3 |
| NASA | UNDECIDED | BLOCKED | P15 | 4.4.2.4, 4.4.2.5, 4.4.2.6, 4.4.2.7, 4.4.2.8, 4.4.2.9, 4.4.2.10, 4.4.2.11, 4.4.2.12, 4.4.2.13, 4.4.2.14, 4.4.2.15, 4.4.2.16, 4.4.2.17, 4.4.2.18, 4.4.2.19 |
| NASA | UNDECIDED | BLOCKED | P15 | 4.4.2.20, 4.4.2.21, 4.4.2.22, 4.4.2.23, 4.4.2.24, 4.4.2.25, 4.4.2.26, 4.4.2.27, 4.4.2.28, 4.4.2.29, 4.4.2.30, 4.4.2.31, 4.4.2.32, 4.4.2.33, 4.4.2.34, 4.4.2.35 |
| NASA | UNDECIDED | BLOCKED | P15 | 4.4.2.36, 4.4.2.37, 4.4.2.38, 4.4.2.39, 4.4.2.40, 4.4.2.41, 4.4.2.42, 4.4.2.43, 4.4.2.44, 4.4.2.45, 4.4.2.46, 4.4.2.47, 4.4.2.48, 4.4.2.49, SASS-01, 4.5-concurrence |
| NASA | UNDECIDED | BLOCKED | P15 | 4.5-reclassification, SWE-024/a, SWE-024/b, SWE-036/SA1/a, SWE-036/SA1/b, SWE-036/SA1/c, SWE-036/SA1/d, SWE-039/a, SWE-039/b, SWE-039/c, SWE-039/d, SWE-039/e, SWE-027/a, SWE-027/b, SWE-027/c, SWE-027/d |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-027/e, SWE-027/f, SWE-015/a, SWE-015/b, SWE-015/c, SWE-015/d, SWE-151/a, SWE-151/b, SWE-151/c, SWE-151/d, SWE-151/e, SWE-151/f, SWE-016/a, SWE-016/b, SWE-016/c, SWE-016/d |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-141/a, SWE-141/b, SWE-141/c, SWE-134/a, SWE-134/b, SWE-134/c, SWE-134/d, SWE-134/e, SWE-134/f, SWE-134/g, SWE-134/h, SWE-134/i, SWE-134/j, SWE-134/k, SWE-134/l, SWE-134/SA4/a |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-134/SA4/b, SWE-146/a, SWE-146/b, SWE-146/c, SWE-146/d, SWE-146/e, SWE-146/f, SWE-146/g, SWE-032/a, SWE-032/b, SWE-148/a, SWE-148/b, SWE-148/c, SWE-148/d, SWE-148/e, SWE-148/f |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-143/a, SWE-143/b, SWE-065a/a, SWE-065b/SA2/a, SWE-065b/SA2/b, SWE-065b/SA2/c, SWE-065b/SA2/d, SWE-065b/SA2/e, SWE-080/SA2/a, SWE-080/SA2/b, SWE-080/SA2/c, SWE-080/SA2/d, SWE-082/a, SWE-082/b, SWE-082/c, SWE-087/a |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-087/b, SWE-087/c, SWE-087/d, SWE-087/e, SWE-088/a, SWE-088/b, SWE-088/c, SWE-088/d, 4.4.2.6/a, 4.4.2.6/b, 4.4.2.6/c, 4.4.2.6/d, 4.4.2.6/e, SWE-094/SA1/recipient1, SWE-094/SA1/recipient2, SWE-094/SA1/recipient3 |
| NASA | UNDECIDED | BLOCKED | P15 | SWE-094/SA1/recipient4 |
| NIST | NO | N/A | P14 P15 | PW.3.1, PW.3.2, PW.4.3, PW.4.5, PW.5.2 |
| NIST | UNDECIDED | BLOCKED | P14 P15 | PO.1.1, PO.1.2, PO.1.3, PO.2.1, PO.2.2, PO.2.3, PO.3.2, PO.3.3, PO.4.1, PO.4.2, PO.5.1, PO.5.2, PS.1.1, PS.2.1, PS.3.1, PS.3.2 |
| NIST | UNDECIDED | BLOCKED | P14 P15 | PW.1.1, PW.1.2, PW.2.1, PW.4.1, PW.4.2, PW.4.4, PW.5.1, PW.6.2, PW.7.1, PW.7.2, PW.8.1, PW.8.2, PW.9.1, PW.9.2, RV.1.1, RV.1.2 |
| NIST | UNDECIDED | BLOCKED | P14 P15 | RV.1.3, RV.2.1, RV.2.2, RV.3.1, RV.3.2, RV.3.3, RV.3.4 |
| NIST | YES | NOT TESTED | P14 P15 | PW.1.3 |
| NIST | YES | PASS | P14 P15 | PO.3.1, PW.6.1 |
| OSV-PyPI | YES | FAIL | P14 | pinned |
| OSV-npm | YES | NOT TESTED | P14 | pinned |
| PyO3-0.29.0 | YES | PASS | P07 | bytes |
| PyO3-async-0.29.0 | YES | NOT TESTED | P06 | cancel |
| Rust-API-Guidelines | NO | N/A | P08 P10 | C-ITER, C-ITER-TY, C-COLLECT, C-NUM-FMT, C-RW-VALUE, C-EVOCATIVE, C-MACRO-ATTR, C-ANYWHERE, C-MACRO-VIS, C-MACRO-TY, C-SMART-PTR, C-OVERLOAD, C-DEREF, C-OBJECT, C-BITFLAG, C-DTOR-FAIL |
| Rust-API-Guidelines | NO | N/A | P08 P10 | C-DTOR-BLOCK, C-SEALED, C-NEWTYPE-HIDE |
| Rust-API-Guidelines | YES | FAIL | P08 P10 | C-CRATE-DOC, C-EXAMPLE, C-FAILURE, C-METADATA, C-CUSTOM-TYPE, C-DEBUG |
| Rust-API-Guidelines | YES | NOT TESTED | P08 P10 | C-CASE, C-CONV, C-GETTER, C-WORD-ORDER, C-COMMON-TRAITS, C-CONV-TRAITS, C-SERDE, C-GOOD-ERR, C-QUESTION-MARK, C-LINK, C-RELNOTES, C-HIDDEN, C-CONV-SPECIFIC, C-NO-OUT, C-GENERIC, C-NEWTYPE |
| Rust-API-Guidelines | YES | NOT TESTED | P08 P10 | C-BUILDER, C-VALIDATE, C-DEBUG-NONEMPTY |
| Rust-API-Guidelines | YES | PASS | P08 P10 | C-FEATURE, C-SEND-SYNC, C-METHOD, C-CTOR, C-INTERMEDIATE, C-CALLER-CONTROL, C-STRUCT-PRIVATE, C-STRUCT-BOUNDS, C-STABLE, C-PERMISSIVE |
| Rust-FLS | YES | NOT TESTED | P07 | alias, race, pointer, access, unwind |
| Rust-Reference-1.94.1 | YES | NOT TESTED | P07 | repr-C, UB |
| Rust-std-1.94.1 | YES | NOT TESTED | P07 | slice |
| RustSec | YES | FAIL | P14 | lock |
| Rustonomicon-1.94.1 | YES | NOT TESTED | P07 | unwind |
| SQLx-0.9.0 | YES | PASS | P05 | statement-cache |
| js-sys-0.3.103 | YES | PASS | P11 | copy |
