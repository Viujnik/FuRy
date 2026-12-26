import asyncio
import os
import sys
from pathlib import Path

from fury import BaseModel, FuryDB, SqlNull


class User(BaseModel):
    id: int
    display_name: str
    payload: bytes
    note: str | None


class Backend(BaseModel):
    pid: int


class Scalar(BaseModel):
    n: int | None


class Text(BaseModel):
    n: str


async def require_failure(operation, expected):
    try:
        await operation
    except RuntimeError as error:
        assert expected in str(error), error
    else:
        raise AssertionError(f"expected {expected}")


async def cancel(waiter):
    assert waiter.cancel()
    try:
        await waiter
    except asyncio.CancelledError:
        return
    raise AssertionError("waiter did not report cancellation")


async def check_timed(url):
    for bad, exception in [(0, ValueError), (2**31, ValueError), (-1, OverflowError),
                           (2**32, OverflowError), ("1", TypeError)]:
        try:
            FuryDB.connect_timed("invalid", 1, bad, 250)
        except exception:
            pass
        else:
            raise AssertionError(f"accepted {bad!r}")

    idle = FuryDB.connect_timed(url, 1, 1000, 250)
    await idle.close()
    await idle.close()
    await require_failure(idle.execute("SELECT 1"), "closed")
    db = FuryDB.connect_timed(url, 1, 1000, 250)
    observer = FuryDB.connect(url, max_connections=1)
    clock = asyncio.get_running_loop().time
    pid = (await db.fetch_one(Backend, "SELECT pg_backend_pid()::bigint AS pid")).pid

    async def active(tag):
        return await observer.execute(
            "SELECT 1 FROM pg_stat_activity WHERE pid = $1::integer "
            "AND state = 'active' AND query LIKE $2", [pid, f"%{tag}%"]
        )

    try:
        for index in range(20):
            async with asyncio.timeout(5):
                tag = f"/* fury_cancel_{index} */"
                start = clock()
                waiter = db.execute(f"SELECT pg_sleep(2) {tag}")
                await asyncio.sleep(0.06)
                assert await active(tag) == 1
                await cancel(waiter)
                cancelled = clock()
                assert await active(tag) == 1
                while await active(tag):
                    await asyncio.sleep(0.005)
                finished = clock()
                assert finished - start < 1, "server did not enforce 250 ms timeout"
                reused = await db.fetch_one(Backend, "SELECT pg_backend_pid()::bigint AS pid")
                assert reused.pid > 0
                print(f"3A {index:02} pid={pid} next_pid={reused.pid} cancel={1000*(cancelled-start):.1f}ms "
                      f"server_done={1000*(finished-start):.1f}ms reuse={1000*(clock()-start):.1f}ms")
                pid = reused.pid
        print("3A 20/20 same pool, abandoned=0")
        async with asyncio.timeout(5):
            await db.execute("CREATE TEMP TABLE queued_writes (id int)")
            holder = db.execute("SELECT pg_sleep(2) /* fury_wait */")
            while not await active("/* fury_wait */"):
                await asyncio.sleep(0.005)
            waiting = db.execute("INSERT INTO queued_writes VALUES (1)")
            await asyncio.sleep(0.02)
            await cancel(waiting)
            await require_failure(holder, "57014")
            assert await db.execute("SELECT 1 FROM queued_writes") == 0
            await require_failure(db.execute("SELECT pg_sleep(2)"), "57014")
            assert (await db.fetch_one(Backend, "SELECT pg_backend_pid()::bigint AS pid")).pid == pid

            holder = db.execute("SELECT pg_sleep(2) /* fury_close */")
            while not await active("/* fury_close */"):
                await asyncio.sleep(0.005)
            closing = db.close()
            await asyncio.sleep(0.02)
            assert not closing.done()
            await require_failure(db.execute("SELECT 1"), "closed")
            await cancel(closing)
            await db.close()
            await require_failure(holder, "57014")
            assert await active("/* fury_close */") == 0
            await require_failure(db.execute("SELECT 1"), "closed")
            print("3A waiting cancellation, timeout, reuse and repeated close passed")
    finally:
        await db.close()
        await observer.close()


QUERY = """SELECT display_name, note, payload, id FROM (VALUES
    (9007199254740993::bigint, 'Ada'::text, decode('', 'hex'), $2),
    (9007199254740994::bigint, 'Лин'::text, decode('00ff', 'hex'), ''::text),
    (9007199254740995::bigint, 'Мира'::text, decode('01', 'hex'), 'Повтор')
) AS users(id, display_name, payload, note) WHERE id >= $1 ORDER BY id"""


def values(row):
    return row.id, row.display_name, row.payload, row.note


async def require_rejection(operation, expected=ValueError):
    try:
        await operation
    except expected:
        return
    raise AssertionError(f"expected {expected.__name__}")


async def check_projections(db):
    for projection, error in [
        ("1::bigint AS other", TypeError),
        ("1::bigint AS n, 2::bigint AS n", ValueError),
        ("'wrong'::text AS n", TypeError),
        ("NULL::text AS n", TypeError),
    ]:
        query = f"SELECT {projection} WHERE $1"
        assert await db.fetch_all(Scalar, query, [False], max_rows=0) == []
        assert await db.fetch_page(Scalar, query, [False], max_rows=0) == b""
        await require_rejection(db.fetch_one(Scalar, query, [False]))
        for read in (db.fetch_one, db.fetch_all, db.fetch_page):
            await require_rejection(read(Scalar, query, [True]), error)
    assert (await db.fetch_one(Scalar, "SELECT 1 AS x, NULL::bigint AS n, 2 AS x")).n is None
    for read in (db.fetch_all, db.fetch_page):
        await require_rejection(read(Scalar, "SELECT 1 AS n", max_rows=0))
        await require_rejection(read(Text, "SELECT n FROM (VALUES ('ok'::text), (NULL)) AS t(n)"), TypeError)
        for limit in (-1, 2**100):
            try:
                await read(Scalar, "SELECT 1 AS n", max_rows=limit)
            except ValueError:
                pass
            else:
                raise AssertionError("accepted invalid row limit")
    for value, name in [(42, "bigint"), ("a", "text"), (None, "integer"),
                        (SqlNull(str), "text"), (True, "boolean"), (42, "bigint")]:
        row = await db.fetch_one(Text, "SELECT pg_typeof($1)::text AS n", [value])
        assert row.n == name
    for value, error in [([], TypeError), (2**63, OverflowError)]:
        try:
            await db.execute("SELECT $1", [value])
        except error:
            pass
        else:
            raise AssertionError("accepted invalid SQL argument")
    assert (await db.fetch_one(Scalar, "SELECT $1 AS n", [2**63 - 1])).n == 2**63 - 1
    assert await db.execute("CREATE TEMP SEQUENCE dispatch") == 0
    sql = "SELECT nextval('dispatch') AS n"
    assert (await db.fetch_one(Scalar, sql)).n == 1
    assert (await db.fetch_all(Scalar, sql))[0].n == 2
    assert await db.fetch_page(Scalar, sql) == Scalar(n=3).to_bytes()
    assert await db.execute(sql) == 1
    assert (await db.fetch_one(Scalar, "SELECT last_value AS n FROM dispatch")).n == 4
    assert await db.execute("UPDATE submitted_laps SET id = 0 WHERE false") == 0
    assert await db.execute("INSERT INTO submitted_laps VALUES (1), (2)") == 2
    print("3B Python projections, OIDs, argument limits, dispatch and affected counts passed")


async def check_postgres(output):
    url = os.environ["FURY_TEST_DATABASE_URL"]
    await check_timed(url)
    db = FuryDB.connect(url, max_connections=1)
    minimum_id = 9_007_199_254_740_993
    null_note = SqlNull(str)
    args = [minimum_id, null_note]
    await db.execute("CREATE TEMP TABLE submitted_laps (id bigint PRIMARY KEY)")
    assert await db.execute("INSERT INTO submitted_laps VALUES ($1)", [minimum_id]) == 1
    await check_projections(db)

    expected = [
        (minimum_id, "Ada", b"", None),
        (minimum_id + 1, "Лин", b"\x00\xff", ""),
        (minimum_id + 2, "Мира", b"\x01", "Повтор"),
    ]
    users = await db.fetch_all(User, QUERY, args, max_rows=3)
    page = await db.fetch_page(User, QUERY, args, max_rows=3)
    assert [values(row) for row in users] == expected
    assert b"".join(row.to_bytes() for row in users) == page
    assert values(await db.fetch_one(User, QUERY, [minimum_id + 2, null_note])) == expected[-1]
    assert [values(row) for row in await db.fetch_all(User, QUERY, [minimum_id + 1, null_note])] == expected[1:]
    await require_rejection(db.fetch_one(User, QUERY, [minimum_id + 1, null_note]))
    for lower_bound in (minimum_id, minimum_id + 3):
        await require_rejection(db.fetch_one(User, QUERY, [lower_bound, null_note]))
    await require_rejection(db.fetch_all(User, QUERY, args, max_rows=2))
    await require_rejection(db.fetch_page(User, QUERY, args, max_rows=2))
    for read in (db.fetch_all, db.fetch_page):
        assert await read(User, QUERY, args, max_rows=100_000)
        await require_rejection(read(User, QUERY, args, max_rows=100_001))
    assert await db.fetch_all(User, QUERY, [minimum_id + 3, null_note], max_rows=0) == []
    output.write_bytes(page)
    await db.close()
    assert [values(row) for row in users] == expected
    for row in users:
        print(row.id, row.display_name, repr(row.note))


if __name__ == "__main__":
    asyncio.run(check_postgres(Path(sys.argv[1])))
