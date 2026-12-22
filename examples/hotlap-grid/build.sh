#!/usr/bin/env bash
set -euo pipefail

project=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$project/../.." && pwd)
target=${CARGO_TARGET_DIR:-"$repo/target"}
[[ "$target" == /* ]] || target="$repo/$target"
build=${HOTLAP_BUILD_DIR:-"$target/hotlap-grid"}
mkdir -p "$build"
build=$(cd "$build" && pwd)

if [[ "$(uname -s)" == Darwin ]]; then
    export CARGO_PROFILE_RELEASE_STRIP=none
    if command -v brew >/dev/null && [[ -z "${OPENSSL_ROOT_DIR:-}" ]]; then
        OPENSSL_ROOT_DIR=$(brew --prefix openssl@3)
        export OPENSSL_ROOT_DIR
    fi
fi
CARGO_TARGET_DIR="$target" cargo build --manifest-path "$repo/Cargo.toml" --locked --release -p fury-ffi -p fury-postgres-ffi
cmake -S "$project" -B "$build" -DCMAKE_BUILD_TYPE=Release -DFURY_NATIVE_DIR="$target/release"
cmake --build "$build" --config Release --parallel 3
mkdir -p "$build/web" "$build/frontend-tools"
cp "$project/frontend/"package{,-lock}.json "$build/frontend-tools/"
if [[ ! -x "$build/frontend-tools/node_modules/.bin/tsc" ]]; then
    npm ci --prefix "$build/frontend-tools" --ignore-scripts --no-audit --no-fund
fi
node "$build/frontend-tools/node_modules/typescript/bin/tsc" \
    --target ES2018 --lib ES2019,DOM,DOM.Iterable --strict --noEmitOnError \
    --outDir "$build/web" "$project/frontend/src/app.ts"
cp "$project/frontend/static/"{index.html,styles.css,track.webp} "$build/web/"
printf 'Hotlap build at %s\n' "$build"
