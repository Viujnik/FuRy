# FuRy

FuRy encodes typed records and database query results with one Rust implementation. Bind a model from Python, Go or C++, then exchange the same bytes between services or read them in the browser through WebAssembly.

The language binding translates native values. A database adapter translates driver rows. The Rust core owns the schema, wire format, edits and limits. See the [binding contract](ARCHITECTURE.md#binding-contract) and [examples by language and database](examples/README.md).

Start with the guide that fits your work.

| Guide | Covers |
| --- | --- |
| [Use FuRy](DEVELOPING.md) | Install a binding, define a model, and send a bounded response from a database to a client. |
| [Understand the internals](ARCHITECTURE.md) | Wire compatibility, ownership, extension boundaries and supported operations. |
| [Contribute to FuRy](CONTRIBUTING.md) | Add and verify a change, reproduce a benchmark and prepare a review. |

## Use the model in your language

| Language | Model setup | Runnable reference |
| --- | --- | --- |
| Python | Inherit from `BaseModel` and annotate the fields | [Python guide](fury-py/README.md) |
| Go | Pass a normal struct to `fury.New[User]()` | [Go round trip](examples/go/memory/roundtrip) |
| C++20 | List the struct members in `FURY_MODEL` and construct `fury::Codec<User>` | [C++ round trip](examples/cpp/memory/roundtrip) |
| TypeScript | Load the model registry and decode a page with WASM | [WebAssembly guide](fury-ts/README.md) |
| Rust | Use a `ModelSchema` and a `BinaryRecord` | [Rust round trip](examples/rust/memory/roundtrip) |

PostgreSQL has native query bindings for Python, Go and C++. MongoDB and ClickHouse feed the shared page writer from Rust. Their current support and type coverage are listed in the [architecture](ARCHITECTURE.md#binding-contract).

FuRy is experimental. [Performance runs](benches/README.md) report HTTP latency, client decoding, response size and process memory for specific workloads.

## Follow one user from the database to the browser

Assume the table has three required columns, `id bigint`, `org_id bigint`, and `display_name text`. The endpoint exposes two of them. The class name supplies the schema name.

```python
from fury import BaseModel, FuryDB


class User(BaseModel):
    id: int
    display_name: str


async def user_page(db: FuryDB, authorized_org_id: int) -> bytes:
    return await db.fetch_page(
        User,
        """
        SELECT id, display_name FROM users
        WHERE org_id = $1 ORDER BY id LIMIT $2::bigint
        """,
        [authorized_org_id, 50],
        max_rows=50,
    )
```

Open the pool during service startup. After authorizing the request, return the bytes from the route. Publish the matching registry with the client.

```typescript
import init, { WasmRegistry } from "@fury/wasm-core";

await init();
const registryResponse = await fetch("/registry.bin");
if (!registryResponse.ok) throw new Error("Could not load the user schema");
const registry = new WasmRegistry(new Uint8Array(await registryResponse.arrayBuffer()));

const response = await fetch("/api/v1/users.fury");
if (!response.ok) throw new Error("Could not load users");

const users = registry.decodePage(
    "User", new Uint8Array(await response.arrayBuffer()), 50,
);
for (const user of users) console.log(user.id.toString(), user.display_name);
```

The page decoder returns an `id` as `bigint`, so a valid PostgreSQL ID such as `9007199254740993` arrives exactly. The SQL query keeps each page small, and the decoder applies its own byte and row limits.

## Run a complete example

The [browser walkthrough](examples/python/postgresql/browser-records/INTERNALS.md) serves three inspectable records. [Quick Quiz](examples/python/postgresql/quick-quiz/README.md) exercises a browser and PostgreSQL and supplies two workloads for comparing codecs. The order feed adds an indexed join over 250,000 orders and 20,000 customers.

Use macOS or Linux, including WSL. Install Git, Rustup, Python 3.14, Node 22 with npm, and the PostgreSQL server tools. Put `initdb` and `pg_ctl` on `PATH`.

```sh
rustup toolchain install 1.94.1 --profile minimal --target wasm32-unknown-unknown
export RUSTUP_TOOLCHAIN=1.94.1
cargo install --locked wasm-pack --version 0.15.0
python3.14 -m venv .venv
source .venv/bin/activate
python -m pip install maturin==1.14.1
bash scripts/test-postgres-local.sh web-serve
```

The script builds the bindings, opens a temporary database, and prints a loopback URL. Open it in a browser and press **Ctrl+C** in the terminal when finished. Use `bash scripts/test-postgres-local.sh web` to run the automated round trip.

[Hotlap Grid](examples/hotlap-grid/README.md) runs a separate C++ site and filesystem companion. The site reads its PostgreSQL leaderboard through FuRy and shares frames with other languages.

## What goes on the wire

A page contains the same self-contained frames you get from individual models. An empty page occupies zero bytes. A frame with just `id = 42` occupies 11 bytes, including its field name and a one-byte integer. A reader opens each frame independently and can retain unfamiliar fields through an edit.

Smaller responses and faster decoding are separate measurements. The order-feed example compares both under the same local workload, with raw sizes and gzip sizes. [Benchmark guide](benches/README.md)

Find the API guides for [Python](fury-py/README.md), [Go](fury-go/README.md), [C++](fury-cpp/README.md), the [C ABI](fury-ffi/README.md), [PostgreSQL](fury-postgres/README.md), [MongoDB](fury-mongodb/README.md), [ClickHouse](fury-clickhouse/README.md), [generation](fury-cli/README.md), [WASM](fury-ts/README.md), and [Rust wire formats](fury-core/README.md). For repository work, see [Contributing](CONTRIBUTING.md), [Security](SECURITY.md), [Changelog](CHANGELOG.md), and the [Apache-2.0 license](LICENSE).
