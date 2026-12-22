"""Compare equal PostgreSQL pages through PyO3 and the Rust C ABI."""

import argparse
import asyncio
from contextlib import ExitStack
import ctypes as c
import os
from pathlib import Path
from statistics import median, quantiles
from time import perf_counter_ns

QUERY = """
SELECT n + 9007199254740992 AS id, 'Пилот ' || (n % 17) AS display_name
FROM generate_series(1::bigint, $1) AS n ORDER BY n
"""
ROWS = (1, 50, 250, 1500)
FURY_I64, FURY_STRING, FURY_PRESENT = 1, 4, 2


class Slice(c.Structure):
    _fields_ = [("data", c.c_char_p), ("length", c.c_size_t)]


class Field(c.Structure):
    _fields_ = [("name", Slice), ("kind", c.c_uint32), ("nullable", c.c_uint32)]


class Cell(c.Structure):
    _fields_ = [("bits", c.c_uint64 * 2), ("data", Slice), ("state", c.c_uint32)]


class SqlArg(c.Structure):
    _fields_ = [("kind", c.c_uint32), ("cell", Cell)]


class Buffer(c.Structure):
    _fields_ = [("data", c.c_void_p), ("length", c.c_size_t)]


def view(text: bytes) -> Slice:
    return Slice(text, len(text))


def bind(library, name, result, *args):
    function = getattr(library, name)
    function.argtypes = args
    function.restype = result
    return function


def check(status: int, operation: str) -> None:
    if status:
        raise RuntimeError(f"{operation} returned FuRy status {status}")


class NativeQuery:
    def __init__(self, resources: ExitStack, library: Path, dsn: str):
        native = c.CDLL(str(library))
        if bind(native, "fury_abi_version", c.c_uint32)() != 1:
            raise RuntimeError("This benchmark expects FuRy ABI version 1")

        pointer = c.c_void_p
        output_handle = c.POINTER(pointer)
        schema_new = bind(
            native, "fury_schema_new", c.c_uint32,
            Slice, c.POINTER(Field), c.c_size_t, output_handle,
        )
        connect = bind(
            native, "fury_pg_connect", c.c_uint32, Slice, c.c_uint32, output_handle,
        )
        self.fetch_page = bind(
            native, "fury_pg_fetch_page", c.c_uint32,
            pointer, pointer, Slice, c.POINTER(SqlArg), c.c_size_t, c.c_size_t,
            c.POINTER(Buffer),
        )
        self.free_buffer = bind(native, "fury_buffer_free", None, Buffer)

        self.schema = pointer()
        fields = (Field * 2)(
            Field(view(b"id"), FURY_I64, 0),
            Field(view(b"display_name"), FURY_STRING, 0),
        )
        check(schema_new(view(b"Driver"), fields, len(fields), c.byref(self.schema)), "schema")
        resources.callback(bind(native, "fury_schema_free", None, pointer), self.schema)

        self.database = pointer()
        check(connect(view(dsn.encode()), 2, c.byref(self.database)), "connect")
        resources.callback(bind(native, "fury_pg_free", None, pointer), self.database)
        self.query = view(QUERY.encode())

    def fetch(self, rows: int) -> bytes:
        argument = SqlArg(FURY_I64, Cell((c.c_uint64 * 2)(rows, 0), Slice(), FURY_PRESENT))
        result = Buffer()
        check(
            self.fetch_page(
                self.database, self.schema, self.query, c.byref(argument), 1, rows,
                c.byref(result),
            ),
            "fetch",
        )
        try:
            return c.string_at(result.data, result.length) if result.length else b""
        finally:
            self.free_buffer(result)


def python_query(dsn: str):
    from fury import BaseModel, FuryDB

    class Driver(BaseModel):
        id: int
        display_name: str

    python = FuryDB.connect(dsn, max_connections=2)

    async def fetch(rows: int) -> bytes:
        return await python.fetch_page(Driver, QUERY, [rows], max_rows=rows)

    return fetch


async def compare(library: Path, dsn: str, samples: int, only: str | None) -> None:
    with ExitStack() as resources:
        methods = []
        if only in (None, "pyo3"):
            methods.append(("PyO3 async", python_query(dsn)))
        if only != "pyo3":
            native = NativeQuery(resources, library, dsn)

            async def direct(rows: int) -> bytes:
                return native.fetch(rows)

            async def worker(rows: int) -> bytes:
                return await asyncio.to_thread(native.fetch, rows)

            if only in (None, "native"):
                methods.append(("C ABI blocking", direct))
            if only in (None, "threaded"):
                methods.append(("C ABI to_thread", worker))

        print("| rows | bytes | Python path | p50 µs | p95 µs |")
        print("| ---: | ---: | --- | ---: | ---: |")
        for rows in ROWS:
            expected = await methods[0][1](rows)
            if not isinstance(expected, bytes) or not expected:
                raise RuntimeError("Expected a nonempty bytes page")
            timings = {name: [] for name, _ in methods}
            for name, run in methods:
                for _ in range(12):
                    if await run(rows) != expected:
                        raise RuntimeError(f"{name} returned different bytes for {rows} rows")
            # Rotate order so no path consistently runs first or last.
            for sample in range(samples):
                first = sample % len(methods)
                for name, run in methods[first:] + methods[:first]:
                    start = perf_counter_ns()
                    result = await run(rows)
                    timings[name].append((perf_counter_ns() - start) / 1000)
                    if result != expected:
                        raise RuntimeError(f"{name} returned different bytes for {rows} rows")
            for name, values in timings.items():
                p95 = quantiles(values, n=20, method="inclusive")[18]
                print(f"| {rows} | {len(expected)} | {name} | {median(values):.2f} | {p95:.2f} |")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=Path, help="fury-ffi built with the postgres feature")
    parser.add_argument("--samples", type=int, default=300)
    parser.add_argument("--only", choices=("pyo3", "native", "threaded"), help="run one path in isolation")
    options = parser.parse_args()
    if options.samples < 20:
        parser.error("--samples must be at least 20")
    dsn = os.environ.get("FURY_TEST_DATABASE_URL")
    if not dsn:
        parser.error("set FURY_TEST_DATABASE_URL to a disposable PostgreSQL instance")
    asyncio.run(compare(options.library.resolve(strict=True), dsn, options.samples, options.only))


if __name__ == "__main__":
    main()
