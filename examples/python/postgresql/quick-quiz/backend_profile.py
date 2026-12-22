"""Profile server-side stages against the quiz's disposable PostgreSQL instance."""

import asyncio
import json
import os
import resource
from statistics import median
import subprocess
import sys
import tracemalloc
from time import perf_counter_ns

import asyncpg
from fury import FuryDB

from app import DEFAULT_CURSOR, ORDERS, PAGE_SIZE, RANKING, RESULT_MODEL, RESULT_PATH, app, ranking_args


async def peak_memory(codec):
    count = int(os.environ.get("QUIZ_BENCH_ITERATIONS", "50"))
    if not 3 <= count <= 1000:
        raise ValueError("Choose 3–1000 requests")
    endpoint = next(route.endpoint for route in app.routes if route.path == RESULT_PATH + "." + codec)
    dsn = os.environ["QUIZ_DATABASE_URL"]

    async def measure():
        for _ in range(count):
            response = await endpoint(DEFAULT_CURSOR)
            assert response.status_code == 200 and response.body
        rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
        kib = rss // 1024 if sys.platform == "darwin" else rss
        print(f"{codec} | Python RSS {kib} KiB peak | {count} queries and encodes")

    if codec in ("fury", "fury-models"):
        app.state.fury = FuryDB.connect(dsn, max_connections=4)
        await measure()
    else:
        async with asyncpg.create_pool(dsn, host=os.environ["QUIZ_PG_SOCKET"], min_size=1, max_size=4) as pool:
            app.state.pool = pool
            await measure()


def memory_processes():
    variants = ["json-direct", "fury", "fury-models"]
    if os.environ.get("QUIZ_COMPARE_CODECS") == "1":
        variants += ["protobuf", "apache-fory", "flatbuffers", "messagepack", "cbor", "avro", "arrow"]
    for codec in variants:
        subprocess.run([sys.executable, __file__, "--memory", codec], check=True)


async def profile(label, operation, count):
    await operation()
    samples = []
    for _ in range(count):
        start = perf_counter_ns()
        await operation()
        samples.append((perf_counter_ns() - start) / 1e6)
    tracemalloc.start()
    try:
        await operation()
        _, peak = tracemalloc.get_traced_memory()
    finally:
        tracemalloc.stop()
    print(f"{label} | p50 {median(samples):.3f} ms | Python traced peak {peak} bytes")


async def main():
    count = int(os.environ.get("QUIZ_BENCH_ITERATIONS", "50"))
    if not 3 <= count <= 1000:
        raise ValueError("Choose 3–1000 samples")
    dsn = os.environ["QUIZ_DATABASE_URL"]
    db = FuryDB.connect(dsn, max_connections=4)
    async with asyncpg.create_pool(dsn, host=os.environ["QUIZ_PG_SOCKET"], min_size=1, max_size=4) as pool:
        async def fetch():
            return await pool.fetch(RANKING, *ranking_args())

        rows = [dict(row) for row in await fetch()]
        await profile("asyncpg query", fetch, count)
        async def page():
            return await db.fetch_page(RESULT_MODEL, RANKING, ranking_args(), max_rows=PAGE_SIZE)

        await profile("SQLx query + FuRy frames", page, count)

        async def legacy():
            models = await db.fetch_all(RESULT_MODEL, RANKING, ranking_args())
            return b"".join(row.to_bytes() for row in models)

        await profile("SQLx query + Python models + join", legacy, count)
        encoders = {"stdlib JSON": lambda data: json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode()}
        if os.environ.get("QUIZ_COMPARE_CODECS") == "1":
            from extra_codecs import encoders as extra_encoders
            if ORDERS:
                from orders_codecs import encode_apache_fory, encode_protobuf
            else:
                from codecs_bench_encode import encode_apache_fory, encode_protobuf
            encoders.update(protobuf=encode_protobuf, apache_fory=encode_apache_fory)
            encoders.update(extra_encoders(ORDERS))
        for name, encode in encoders.items():
            async def encode_snapshot():
                return encode(rows)

            await profile(f"{name} encode from dicts", encode_snapshot, count)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["--memory", codec]:
            asyncio.run(peak_memory(codec))
        case ["--memory"]:
            memory_processes()
        case []:
            asyncio.run(main())
        case _:
            raise SystemExit("usage: backend_profile.py [--memory [codec]]")
