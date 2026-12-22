#!/usr/bin/env bash
set -euo pipefail
interop=$(cd "$(dirname "$0")" && pwd)
project=$(cd "$interop/.." && pwd)
repo=$(cd "$project/../.." && pwd)
target=${CARGO_TARGET_DIR:-"$repo/target"}
[[ "$target" == /* ]] || target="$repo/$target"
python="$target/bindings/current/venv/bin/python"
[[ -x "$python" ]] || { echo "Build Python with bash scripts/check-bindings.sh" >&2; exit 1; }
build=$(mktemp -d "$target/bindings/relay.XXXXXXXX")
if [[ "$(uname -s)" == Darwin ]]; then
    export CARGO_PROFILE_RELEASE_STRIP=none
fi
CARGO_TARGET_DIR="$target" cargo build --manifest-path "$repo/Cargo.toml" --locked --release -p fury-ffi
"${CXX:-c++}" -std=c++20 -O2 -Wall -Wextra -Werror \
    -I"$repo/fury-cpp/include" -I"$repo/fury-ffi/include" -L"$target/release" \
    -Wl,-rpath,"$target/release" "$interop/cpp/main.cpp" -lfury_ffi -o "$build/hotlap-fury-relay"
export CGO_ENABLED=1
export CGO_LDFLAGS="\"-L$target/release\" \"-Wl,-rpath,$target/release\" ${CGO_LDFLAGS:-}"
cd "$interop/go"
go build -o "$build/hotlap-go-relay" .
for kind in text null empty; do
    "$python" -I "$interop/python/relay.py" send "$kind" > "$build/$kind.python.fury"
    "$build/hotlap-go-relay" < "$build/$kind.python.fury" > "$build/$kind.go.fury"
    "$build/hotlap-fury-relay" < "$build/$kind.go.fury" > "$build/$kind.cpp.fury"
    "$python" -I "$interop/python/relay.py" receive "$kind" < "$build/$kind.cpp.fury"
done
printf 'Exchange frames at %s\n' "$build"
