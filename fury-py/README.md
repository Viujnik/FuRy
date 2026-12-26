# FuRy for Python

The base wheel exposes `BaseModel`. Build with the `postgres` feature to include `FuryDB`. Both variants expose the same model API.

```sh
FURY_PYTHON=python3.14 bash scripts/check-bindings.sh
FURY_PY_POSTGRES=1 FURY_PYTHON=python3.14 bash scripts/check-bindings.sh
```

For a direct Maturin build, pass `--features extension-module` for models or `--features extension-module,postgres` to include the PostgreSQL client.

Both wheels were installed and tested with CPython 3.14.10 and maturin 1.14.1 on macOS arm64. The PostgreSQL wheel uses SQLx 0.9.0 with pin-project-lite 0.2.19 in its async dependencies. Install msgspec 0.23.0 separately for the [PostgreSQL benchmark](../benches/README.md). [Build and exchange results](../docs/readiness/evidence/2A.md)

## Query PostgreSQL

Define a model for the columns an endpoint returns. For example, an account list can return a stable ID and a name.

```python
from fury import BaseModel, FuryDB


class User(BaseModel):
    id: int
    display_name: str


db = FuryDB.connect_timed(database_url, 4, 2000, 5000)


async def first_page(org_id: int) -> bytes:
    return await db.fetch_page(
        User,
        "SELECT id, display_name FROM users WHERE org_id = $1 ORDER BY id LIMIT $2::bigint",
        [org_id, 50],
        max_rows=50,
    )
```

Create the pool at startup. Both connect calls are synchronous. Use `await asyncio.to_thread(FuryDB.connect_timed, database_url, 4, 2000, 5000)` to keep an event loop responsive. The arguments set pool size, acquisition time and server statement time in milliseconds. Each integer must be in 1..2147483647. Invalid settings raise `ValueError`, wrong types raise `TypeError`, and values outside the unsigned 32-bit representation raise `OverflowError`. The original `connect` keeps driver and server defaults.

Await `db.close()` in a `finally` block at shutdown. It stops new acquisitions and waits for existing leases. After cancelling a close waiter, call `await db.close()` again. Cancelling a query waiter raises `asyncio.CancelledError`. The server may continue until its statement timeout, and the write outcome can be uncertain. Check the [pool contract and tested versions](../docs/readiness/evidence/3A.md).

Pass an organization the caller may access. The SQL limit bounds the query and `max_rows` caps the number of frames written into the Python bytes object.

Use `fetch_one` when you need exactly one row as a model. It reports the actual count when zero or multiple rows match. `fetch_all` returns models in query order and `fetch_page` returns their concatenated v3 frames. The respective defaults are 100,000 rows for `None` and 1,000 rows. Both accept 0 through 100,000 and cap the result at 100,000 fields and 16 MiB including headers. Zero permits only an empty result.

Empty queries return `[]` or `b""` without validating SQL aliases or column types. Test each projection with a matching row. Missing or incompatible fields, including mistyped NULL, raise `TypeError`. Duplicate selected aliases, cardinality and limit failures raise `ValueError`. A driver failure raises `RuntimeError` and includes the PostgreSQL error code when available. Failures return no partial results. `execute` returns the number of affected rows. Coordinate transactions in your database layer. [Projection tests and versions](../docs/readiness/evidence/3B.md)

## Describe the type you actually query

Python `int` means signed 64-bit. A field declared `str | None` can hold SQL null. FuRy also supports booleans, bytes, dates, timestamps, floats, and UUID values. Project decimal amounts to exact integer cents when that matches the domain. Use a timezone-naive value for PostgreSQL `timestamp` and choose an explicit conversion for `timestamptz`.

Use `from fury import SqlNull` and pass `SqlNull(str)` as an argument when the parameter should be a PostgreSQL text NULL. The type can also be `int`, `bytes`, `UUID` or another supported scalar annotation. A bare `None` continues to bind as a PostgreSQL `integer` NULL.

Queries use the descriptor attached to the supplied Python class. The default wire schema name is the class name. If billing and shipping publish different orders in one registry, use distinct names such as `BillingOrder` and `ShippingOrder`. [Generate the client](../fury-cli/README.md)

## In-memory models

Declare fields once on a subclass. Construct the model with keyword values and use the same type to decode its bytes.

```python
from fury import BaseModel

class User(BaseModel):
    id: int
    display_name: str
    note: str | None

row = User(id=42, display_name="Лин")
restored = User.from_bytes(row.to_bytes())
restored.update_field("display_name", "Ада")
```

Class field defaults apply when a keyword is omitted. Assignment to a declared field updates the frame using the same validation as `update_field`. A returned list or dictionary is a Python value. Assign it back to persist an in-place mutation. A missing nullable field in an older frame reads as `None`.

Ordinary model imports register schemas in memory. During CLI emission the legacy path requires a successful cache write for each registration. A failed encoding or write rejects that registration. The 4 MiB limit applies to the complete serialized registry, so a valid in-memory model can fail during emission. [Registry behavior and tested versions](../docs/readiness/evidence/1B.md)

Lists and maps use `list[T]` and `dict[K, V]`. Use `Annotated[int, "UInt64"]` or another core integer width when the default signed 64-bit `int` does not match the protocol. `Annotated[float, "Float32"]` selects single precision. UUID fields return `uuid.UUID` values. The serializer validates type, depth and size, and a failed update preserves the existing record.
