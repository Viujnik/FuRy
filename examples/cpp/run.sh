#!/usr/bin/env bash
set -euo pipefail

examples=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$examples/../.." && pwd)
target=${CARGO_TARGET_DIR:-$repo/target}
[[ "$target" = /* ]] || target="$repo/$target"
cargo_args=(--locked --release)
library=fury_ffi
includes=(-I"$repo/fury-cpp/include" -I"$repo/fury-ffi/include")
case "${1:-memory}" in
    memory) project=memory/roundtrip ;;
    postgresql)
        project=postgresql/records
        library=fury_postgres_ffi
        includes+=(-I"$repo/fury-postgres/ffi/include")
        ;;
    test) project=test ;;
    *) echo "usage: bash examples/cpp/run.sh [memory|postgresql|test]" >&2; exit 2 ;;
esac
if [[ "$(uname -s)" == Darwin ]]; then
    export CARGO_PROFILE_RELEASE_STRIP=none
fi
CARGO_TARGET_DIR="$target" cargo build --manifest-path "$repo/Cargo.toml" "${cargo_args[@]}" -p "${library//_/-}"
output="$target/fury-cpp-${project##*/}"
source="$examples/$project/main.cpp"
if [[ "$project" == test ]]; then source="$repo/fury-cpp/tests/contract.cpp"; fi
build_client() {
    "${CXX:-c++}" -std=c++20 -O2 -Wall -Wextra -Werror \
        "${includes[@]}" "$@" -L"$target/release" "-Wl,-rpath,$target/release" "-l$library"
}
if [[ "$project" == postgresql/records ]]; then
    build_client -DFURY_TEST_POSTGRES "$repo/fury-cpp/tests/contract.cpp" -o "$target/fury-cpp-postgres-contract"
    "$target/fury-cpp-postgres-contract"
fi
build_client "$source" -o "$output"
exec "$output"
