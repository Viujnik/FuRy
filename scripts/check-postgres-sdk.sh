#!/usr/bin/env bash
set -euo pipefail

: "${FURY_TEST_DATABASE_URL:?set the URL of a disposable PostgreSQL database}"
repo=$(cd "$(dirname "$0")/.." && pwd)
target=${CARGO_TARGET_DIR:-"$repo/target"}
[[ "$target" == /* ]] || target="$repo/$target"
export CARGO_TARGET_DIR="$target"

python="$target/bindings/current/venv/bin/python"
if [[ ! -x "$python" ]] || ! "$python" -I -c 'from fury import FuryDB, SqlNull'; then
    echo "Build the PostgreSQL wheel with bash scripts/check-bindings.sh --postgres" >&2
    exit 1
fi

build=$(mktemp -d "$target/bindings/postgres-exchange.XXXXXXXX")
FURY_TEST_PAGE_OUTPUT="$build/rust.fury" cargo test --locked --manifest-path "$repo/Cargo.toml" \
    -p fury-postgres --test postgres_contract -- --ignored --exact shared_user_fixture
"$python" -I "$repo/fury-py/tests/interop/postgres.py" "$build/python.fury"
FURY_TEST_PAGE_OUTPUT="$build/go.fury" bash "$repo/examples/go/run.sh" postgresql
FURY_TEST_PAGE_OUTPUT="$build/cpp.fury" bash "$repo/examples/cpp/run.sh" postgresql
cmp "$build/python.fury" "$build/go.fury"
cmp "$build/python.fury" "$build/cpp.fury"
cmp "$build/python.fury" "$build/rust.fury"
printf 'Matching PostgreSQL pages at %s\n' "$build"
