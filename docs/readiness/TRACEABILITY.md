# Evidence routing

The authoritative [index](../../PRODUCT_REQUIREMENTS.md#complete-audit-key-index) retains 2,003 unique (source, id) rows as groups with unchanged applicability, result and requirement IDs. Its SHA-256 reference identifies the original MATRIX.csv. For each key take its P destinations from that index, then the source owner below and the task-specific anchors. All positions reach 9A. A specialist task adds evidence, never overwrites a historic result. NO keeps its original exclusion. UNDECIDED needs a profile decision and evidence before promotion. Source ownership alone does not make a clause mandatory.

| Matrix source | Rows | Assigned tasks | Required output |
|---|---:|---|---|
| ASVS-5.0.0 | 345 | 7A, 9A | Distinguish application-specific historical results and current local-only scope. No hosting approval. |
| NIST | 47 | 2A, 6A, 6B, 9A | Build, dependency and provenance artifacts. Organizational records remain separate. |
| NASA | 449 | 9A | No mission profile. Preserve original undecided or blocked results. |
| ISO25010-PRELIMINARY | 9 | 9A | No normative mapping without the applicable full edition. |
| ISO-preview | 16 | 9A | Preserve preview scope only. |
| ATAM-METHOD | 5 | 8A, 9A | Scenarios, alternatives and unconfirmed stakeholder assumptions. |
| ATAM-2000 | 9 | 8A, 9A | Workload results, sensitivity and trade-offs. |
| Rust-API-Guidelines | 54 | 1A, 1B, 4B, 6A, 6B | API, generic bounds, docs, failure and consumer evidence. |
| ANSSI-Rust-Guide | 61 | 2A, 5A, 6A | Dependency policy, compiler checks, ownership and lint scope. |
| Rust-FLS | 5 | 5A | Aliasing, lifetime, cross-thread and unwind assumptions. |
| High-Assurance-Rust | 4 | 1A, 4A, 6B, 9A | Independent oracles and explicit evidence limits. |
| Rust-Reference-1.94.1 | 2 | 4E, 5A | Layout and validity on each actual target. |
| Rustonomicon-1.94.1 | 1 | 5A | Native boundary error handling. |
| Rust-std-1.94.1 | 1 | 5A | Slice ownership and lifetime. |
| Go-1.25.3 | 1 | 4E, 5A | Pin duration and race tests on tested toolchains. |
| PyO3-0.29.0 | 1 | 4C, 5A | Owning bytes and release. |
| PyO3-async-0.29.0 | 1 | 3A | Awaiter cancellation and server observation. |
| SQLx-0.9.0 | 1 | 3A, 3B | Pool, OID and projection contracts. |
| RustSec | 1 | 2A | Locked graph and disposition. |
| MongoDB-3.10.2 | 1 | 3C | Limit and cursor controls. |
| ClickHouse-0.14.2 | 1 | 3C | Cursor and borrow controls. |
| js-sys-0.3.103 | 1 | 4D, 5A | Bounded copy and ownership. |
| OSV-PyPI | 1 | 2A | Python dependency inventories. |
| OSV-npm | 1 | 2A | All selected lockfiles. |
| CWE-5.1 | 985 | 1A, 1B, 3A, 3B, 4A, 4D, 5A, 7A, 9A | Route by P and recorded scenario. Classification only. Preserve untriaged rows. |

## Task evidence

| Task | Profile and operation | Evidence |
|---|---|---|
| 1A | Rust schema restoration, registry import, scalar record and page, PostgreSQL projection | [F01 controls, exact keys and release measurements](evidence/1A.md) |
| 1B | Rust memory registration, snapshot selection, import and legacy cache publication, WASM limits | [F05 controls, exact keys and lock timings](evidence/1B.md) |
| 3A | Rust, Python, Go, C++ and C ABI 1 PostgreSQL lifecycle | [F03 pool limits, cancellation, reuse, TLS and shutdown](evidence/3A.md) |
| 3B | Rust, Python, Go and C++ PostgreSQL result contracts | [F04 projection, dispatch, bounds and four-way page comparison](evidence/3B.md) |
| 3C | Experimental Rust MongoDB and ClickHouse adapters | [Independent builds, server limits, typed cursor and recovery](evidence/3C.md) |

## Finding ownership

| Finding | Owner | Evidence for closure or disposition |
|---|---|---|
| F01 | 1A, 3B | Direct JSON and bincode, cache and consumer comparisons, SQL alias control |
| F02 | 2A, 6B | Actual dependency job, unchanged pin/format obligations |
| F03 | 3A, 5A | [3A lifecycle evidence](evidence/3A.md) and 5A native symbol verification |
| F04 | 3B | [Matched zero/one-row projection controls](evidence/3B.md) |
| F05 | 1B, 4D | Snapshot edges, revision, publication and exact generator |
| F06 | 7A, 9A | Local-only disposition. No closure for a hosted service |
| F07 | 4A–4E, 6B | Bundle identity, exact values, versioned clients, rollback |
| F08 | 6A, 6B | Public declarations, docs, install checks and lint evidence |
| F09 | 7A, 9A | File lifecycle controls. No closure for a hosted service |

Record the original criterion, method, profile, operation, tool versions, revision, observed and expected outcomes, result, evidence digest or location, residual risk and reviewer in the new ledger. If a pinned standard or driver changes, preserve the old key and attach a new versioned mapping. Do not copy external normative text into the repository.
