#!/usr/bin/env bash
set -euo pipefail

examples=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$examples/../.." && pwd)
target=${CARGO_TARGET_DIR:-$repo/target}
[[ "$target" = /* ]] || target="$repo/$target"
cargo_args=(--locked --release -p fury-ffi)

case "${1:-memory}" in
    memory)
        go_args=(./memory/roundtrip)
        ;;
    test) ;;
    postgresql|postgresql-test)
        : "${FURY_TEST_DATABASE_URL:?set the URL of a disposable PostgreSQL database}"
        cargo_args=(--locked --release -p fury-postgres-ffi)
        go_args=(-tags postgres ./postgresql/records)
        ;;
    *)
        echo "usage: bash examples/go/run.sh [memory|postgresql|postgresql-test|test]" >&2
        exit 2
        ;;
esac

if [[ "$(uname -s)" == Darwin ]]; then
    # Keep the Mach-O string table aligned for the system linker.
    export CARGO_PROFILE_RELEASE_STRIP=none
fi
CARGO_TARGET_DIR="$target" cargo build --manifest-path "$repo/Cargo.toml" \
    "${cargo_args[@]}"
export CGO_ENABLED=1
export CGO_LDFLAGS="\"-L$target/release\" \"-Wl,-rpath,$target/release\" ${CGO_LDFLAGS:-}"
if [[ "${1:-memory}" == test ]]; then
    cmp "$repo/fury-ffi/include/fury/abi.h" "$repo/fury-go/include/fury/abi.h"
    cmp "$repo/fury-postgres/ffi/include/fury/postgres_abi.h" "$repo/fury-go/include/fury/postgres_abi.h"
    cd "$repo/fury-go"
    go vet ./...
    exec go test -race ./...
fi
if [[ "${1:-memory}" == postgresql-test ]]; then
    cd "$repo/fury-go"
    exec go test -race -tags postgres ./...
fi
cd "$examples"
exec go run "${go_args[@]}"
