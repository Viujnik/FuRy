# FuRy implementation roadmap

The design follows the review at f8680ae. Local implementation evidence is available for [1A](evidence/1A.md), [1B](evidence/1B.md), [2A](evidence/2A.md), [3A](evidence/3A.md), [3B](evidence/3B.md) and [3C](evidence/3C.md). The baseline exception does not apply. No task grants permission to merge, release or change a public contract outside its named delta.

[Target architecture](TARGET_ARCHITECTURE.md) · [Compatibility and migration](COMPATIBILITY.md) · [Product requirements](../../PRODUCT_REQUIREMENTS.md) · [SDK contract](../../SDK_CONTRACT.md) · [Baseline](../../BASELINE.md) · [Evidence](../../ARCHITECTURE_DECISIONS.md)

## Task order

Read the rows in order for sequential execution. The dependency column gives the minimum completion set for parallel work, in addition to the design and stage 0. Stage numbers group ownership. A lower-numbered independent task need not delay another branch. Resolve common file ownership before integrating.

| Task | Deliverable | Requires | Requirements |
|---|---|---|---|
| [1A](tasks/1A.md) | Restore ModelSchema exactly once | 0 | P01, P03, P04, P05, P08, P09, P11, P17 |
| [1B](tasks/1B.md) | Separate registration from snapshot publication | 1A | P01, P08, P09, P11, P17 |
| [2A](tasks/2A.md) | Restore a reproducible dependency set | 0 | P09, P12, P14, P15 |
| [3A](tasks/3A.md) | Bound PostgreSQL waiting and define shutdown | 2A | P05, P06, P07, P08, P09, P11 |
| [3B](tasks/3B.md) | Unify SQL result semantics without a second query | 1A, 3A | P02, P03, P05, P06, P08, P10 |
| [3C](tasks/3C.md) | Keep optional drivers independent | 2A | P02, P03, P05, P06, P12, P17 |
| [4A](tasks/4A.md) | Freeze the scalar and bundle interoperability corpus | 1B, 2A | P01, P02, P03, P04, P07, P08, P09, P11, P15 |
| [4B](tasks/4B.md) | Give Rust one typed declaration and reusable codec | 4A, 3B | P01, P02, P03, P05, P08, P10, P12, P17 |
| [4C](tasks/4C.md) | Add module-level Python scalar page operations | 4A, 3B | P01, P02, P03, P04, P07, P08, P10 |
| [4D](tasks/4D.md) | Generate exact TypeScript clients from isolated snapshots | 1B, 4A, 4C | P01, P02, P03, P04, P07, P08, P09, P10, P11, P12 |
| [4E](tasks/4E.md) | Conform Go and C++ model operations | 4A, 3B | P02, P03, P05, P07, P08, P09, P10 |
| [5A](tasks/5A.md) | Lock ABI 1 layout and resource ownership | 3A, 4B, 4C, 4D, 4E | P07, P08, P09, P11, P13 |
| [6A](tasks/6A.md) | Publish the SDK reference and installable package set | 5A, 3C | P07, P08, P09, P10, P12, P14 |
| [6B](tasks/6B.md) | Enforce compatibility against released consumers | 6A | P01, P02, P04, P08, P09, P14, P15 |
| [7A](tasks/7A.md) | Constrain examples to local use and test their boundaries | 6B | P03, P05, P06, P10, P11, P16 |
| [8A](tasks/8A.md) | Measure comparable release workloads and enforce regression limits | 6B | P02, P03, P07, P10, P13, P15, P17 |
| [9A](tasks/9A.md) | Decide admission for one immutable release | 7A, 8A | P01, P02, P03, P04, P05, P06, P07, P08, P09, P10, P11, P12, P13, P14, P15, P16, P17 |

## Git workflow

Starting with 3C, use a separate new branch and pull request for each task. Before each task, inspect the working tree, preserve existing work and refresh the remote base. Substitute the current task ID for `3c` in the example.

```sh
git status -sb
git fetch origin refactor/production-readiness
git rev-parse origin/refactor/production-readiness
git switch -c feat/readiness-3c origin/refactor/production-readiness
```

1. Record the base SHA. Review the task diff, run its local checks and commit only its changes and evidence. Push the new branch normally and open a PR targeting `refactor/production-readiness`. Never reuse a stale branch, force-push, rewrite published history or push directly to the integration branch.
2. Verify the current PR head and base, required reviews, successful **FuRy required**, the actual **compatibility** comparison against the PR base and all task-specific jobs. A skipped or missing check, a push-only run or an earlier head cannot satisfy this gate. Fix failures without weakening checks. If the base advances, integrate the refreshed base with an ordinary merge, resolve conflicts and verify the resulting revision again.
3. Merge the reviewed head through GitHub only after the gates pass. Fetch the integration branch again and verify the merge. Start the next task from the refreshed remote tip. A task merge grants no release or deployment authority.

## Common acceptance

1. Start from the integrated refactor/production-readiness line, record the starting SHA, preserve unrelated changes and follow [project checks](../../AGENTS.md). Use the current sources and the operations in the task. B is 615eab2df58fbcf4c04fcba597723c33d6d299fd. C is the candidate under test. Target declarations describe future implementation. Existing declarations without an explicit delta stay compatible.

2. Freeze the failing regression or baseline oracle before editing. Add the tests in each task, including failures and unchanged-state assertions. For code changes run `bash scripts/check-rust.sh`. For wire, CLI or bindings also run `bash scripts/check-bindings.sh` and affected PostgreSQL, native, browser or adapter jobs. Check actual job selection. Add task-specific CI coverage if path selection misses it. New test files and packages named in tasks are deliverables, not pre-existing commands.

3. Preserve historical frames, caches and audit totals. Fresh writers emit v3. A changed hot path requires paired release measurements and investigation of supported slowdowns before merge. A failed gate, unavailable required environment or missing input stays explicit. No stage closes on documentation alone.

4. Every task records evidence against the exact (source,id), profile, SDK operation and revision. The [routing table](TRACEABILITY.md) assigns review responsibility for all 25 sources. The original matrix digest and per-key result remain in the product index. A link denotes scope, never conformance. Task 9A reconciles the complete ledger.

5. Update SDK_CONTRACT.md only for implemented and verified deltas. Preserve the observed baseline. Source review, staged diff checks and a successful FuRy required for the integrated code are separate from sign-off of the plan.

## Completion boundaries

Stage 1 closes when 1A and 1B pass. Stage 2 closes on the dependency policy and complete consumer results. Stages 3 and 4 close after all corresponding cards pass. Stage 5 signs off ownership. Stage 6 closes on installed old/new consumers. Stage 7 signs off only local examples. Stage 8 establishes engineering regression results. Stage 9 records an explicit release decision. F06/F09 remain service blockers if hosting is ever requested. No service is selected for this release.
