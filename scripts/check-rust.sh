#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --features fury-py/postgres -- -D warnings
cargo test --locked --workspace
cargo test --locked -p fury-core --no-default-features
cargo run --locked -p fury-example-roundtrip
RUSTDOCFLAGS=-Dwarnings cargo doc --locked --workspace --lib --no-deps
for script in scripts/*.sh benches/scripts/*.sh examples/{go,cpp}/run.sh examples/python/postgresql/quick-quiz/run.sh examples/hotlap-grid/interop/run.sh; do
    bash -n "$script"
done
