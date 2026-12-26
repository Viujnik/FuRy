# FuRy engineering checks

## Git workflow for production readiness

Starting with 3C, follow the [readiness Git workflow](docs/readiness/README.md#git-workflow) for every task. Fetch the current `origin/refactor/production-readiness` before starting. Create a fresh branch per task from that remote tip and open a PR into `refactor/production-readiness`. Verify the PR head, base and actual successful `FuRy required`, compatibility and task-specific checks before merging through GitHub. Refresh the base after integration. Never reuse stale branches, force-push, push directly to the integration branch or weaken checks.

## Engineering checks

- Work in the canonical checkout. Use the Russian mirror as a reference.
- Run `bash scripts/check-rust.sh` and preserve intentional dependency pins in Cargo.lock.
- Run the clean-install interop tests through `bash scripts/check-bindings.sh` for wire, CLI or binding changes. Use `bash scripts/test-postgres-local.sh bindings` to exercise PostgreSQL end to end.
- Preserve public signatures and wire-v2 data. Document compatibility changes and add tests that fail before the fix.
- Compare identical workloads in release builds. Investigate statistically supported slowdowns before merging.
- Require **FuRy required** on `develop`. Record actual checks and tested environments before claiming support.
