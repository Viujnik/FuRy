#!/usr/bin/env bash
set -euo pipefail

project=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$project/../.." && pwd)
target=${CARGO_TARGET_DIR:-"$repo/target"}
[[ "$target" == /* ]] || target="$repo/$target"
build=${HOTLAP_BUILD_DIR:-"$target/hotlap-grid"}
mode=${1:-serve}
case "$mode" in serve|test|bench|audit-files|prune-old-files) ;;
    *) echo "usage: bash $0 [serve|test|bench|audit-files|prune-old-files]" >&2; exit 2 ;;
esac

if [[ "${HOTLAP_REUSE_BUILD:-0}" != 1 ]]; then bash "$project/build.sh"; fi
[[ -x "$build/hotlap-server" && -r "$build/web/index.html" ]] || { echo "Run the Hotlap build first" >&2; exit 1; }
if command -v pg_config >/dev/null; then export PATH="$(pg_config --bindir):$PATH"; fi
for program in initdb pg_ctl psql createdb curl; do
    command -v "$program" >/dev/null || { echo "Install PostgreSQL server tools; missing $program" >&2; exit 1; }
done

umask 077
temporary=$(mktemp -d /tmp/hotlap-cpp.XXXXXXXX)
state=${HOTLAP_STATE_DIR:-"$target/hotlap-state"}
if [[ "$mode" == test || "$mode" == bench ]]; then state="$temporary/state"; fi
mkdir -p "$state"
state=$(cd "$state" && pwd)
socket="$temporary/socket"
mkdir "$socket"
server_pid=
postgres_started=0
cleanup() {
    if [[ -n "$server_pid" ]]; then kill "$server_pid" 2>/dev/null || true; wait "$server_pid" 2>/dev/null || true; fi
    if [[ "$postgres_started" == 1 ]]; then pg_ctl -D "$state/db" -m fast -w stop >/dev/null; fi
    rm -r -- "$temporary"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
if [[ ! -f "$state/db/PG_VERSION" ]]; then
    initdb -D "$state/db" -A trust -U hotlap --locale=C --encoding=UTF8 >/dev/null
fi
pg_ctl -D "$state/db" -l "$state/postgres.log" -o "-k $socket -h ''" -w start >/dev/null
postgres_started=1
if [[ $(psql -h "$socket" -U hotlap -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname='hotlap_cpp'") != 1 ]]; then
    createdb -h "$socket" -U hotlap hotlap_cpp
fi
psql -h "$socket" -U hotlap -d hotlap_cpp -v ON_ERROR_STOP=1 -qf "$project/server/db/schema.sql"
if [[ "$mode" != test && "$mode" != bench ]]; then
    port=${HOTLAP_PORT:-8011}
else
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
fi
export HOTLAP_PORT="$port"
export HOTLAP_DATABASE_URL="postgresql://hotlap@localhost/hotlap_cpp?host=$socket"
export HOTLAP_WEB_ROOT="$build/web"
export HOTLAP_GHOST_DIR="$state/ghosts"
export HOTLAP_ORIGIN="http://127.0.0.1:$port"
if [[ "$mode" == audit-files || "$mode" == prune-old-files ]]; then
    "$build/hotlap-server" "--$mode"
    exit 0
fi
"$build/hotlap-server" &
server_pid=$!
for ((attempt=0; attempt<100; attempt++)); do
    if curl -fsS "$HOTLAP_ORIGIN/api/health" >/dev/null 2>&1; then break; fi
    kill -0 "$server_pid"
    sleep .05
done
curl -fsS "$HOTLAP_ORIGIN/api/health" >/dev/null
case "$mode" in
    serve) wait "$server_pid" ;;
    test)
        ctest --test-dir "$build" --output-on-failure
        python3 "$project/tests/smoke.py" "$HOTLAP_ORIGIN" "$socket" "$build/hotlap-watcher"
        kill "$server_pid"
        wait "$server_pid" || true
        server_pid=
        "$build/hotlap-server" --audit-files
        "$build/hotlap-server" --prune-old-files
        test ! -f "$HOTLAP_GHOST_DIR/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        ;;
    bench)
        python3 "$project/benches/web.py" "$HOTLAP_ORIGIN" "$socket" "$server_pid" "$build/web"
        python3 "$project/benches/watcher.py" "$build/hotlap-watcher"
        ;;
esac
