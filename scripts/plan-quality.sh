#!/usr/bin/env bash
set -euo pipefail

rust=false
interoperability=false
native=false
adapters=false
hotlap=false
dependencies=false
# Readiness PRs require the base comparison even for adapter-only or docs changes.
compatibility=${FURY_READINESS_PR:-false}

all_checks() {
    rust=true
    interoperability=true
    native=true
    adapters=true
    hotlap=true
    dependencies=true
    compatibility=true
}

if [[ "${1:-}" == --all ]]; then
    all_checks
else
    # Input is the NUL-delimited path stream from git diff --name-only -z.
    while IFS= read -r -d '' path; do
        case "$path" in
            */package.json|*/package-lock.json|*/requirements.txt|*/pyproject.toml|*/uv.lock|*/Cargo.toml)
                dependencies=true ;;
        esac
        case "$path" in
            *.md|LICENSE|.gitignore) ;;
            fury-core/benches/*) rust=true ;;
            fury-core/*) rust=true; interoperability=true; native=true; adapters=true; hotlap=true; compatibility=true ;;
            fury-postgres/*|scripts/test-postgres-local.sh|scripts/test-postgres-tls-local.sh|scripts/check-postgres-sdk.sh)
                rust=true; interoperability=true; native=true; hotlap=true ;;
            fury-ffi/*) rust=true; interoperability=true; native=true; hotlap=true ;;
            fury-mongodb/*|fury-clickhouse/*|examples/rust/mongodb/*|examples/rust/clickhouse/*)
                rust=true; adapters=true ;;
            examples/rust/*) rust=true ;;
            fury-py/*|fury-ts/*|fury-cli/*) rust=true; interoperability=true ;;
            fury-go/*) interoperability=true; native=true ;;
            examples/go/*|examples/cpp/*) native=true ;;
            fury-cpp/*) interoperability=true; native=true; hotlap=true ;;
            examples/hotlap-grid/interop/*) interoperability=true; hotlap=true ;;
            examples/hotlap-grid/*) hotlap=true ;;
            examples/python/*|benches/*|scripts/check-bindings.sh|scripts/check-benchmarks.sh|scripts/check-web-demo.sh)
                interoperability=true ;;
            *) all_checks ;;
        esac
    done
fi

printf 'rust=%s\ninteroperability=%s\nnative=%s\nadapters=%s\nhotlap=%s\ndependencies=%s\ncompatibility=%s\n' \
    "$rust" "$interoperability" "$native" "$adapters" "$hotlap" "$dependencies" "$compatibility"
