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


QUERY = """SELECT display_name, note, payload, id FROM (VALUES
    (9007199254740993::bigint, 'Ada'::text, decode('', 'hex'), $2),
    (9007199254740994::bigint, 'Лин'::text, decode('00ff', 'hex'), ''::text),
    (9007199254740995::bigint, 'Мира'::text, decode('01', 'hex'), 'Повтор')
) AS users(id, display_name, payload, note) WHERE id >= $1 ORDER BY id"""


def values(row):
    return row.id, row.display_name, row.payload, row.note


async def require_rejection(operation):
    try:
        await operation
    except ValueError:
        return
    raise AssertionError("query succeeded despite its row constraint")


async def check_postgres(output):
    db = FuryDB.connect(os.environ["FURY_TEST_DATABASE_URL"], max_connections=1)
    minimum_id = 9_007_199_254_740_993
    null_note = SqlNull(str)
    args = [minimum_id, null_note]
    await db.execute("CREATE TEMP TABLE submitted_laps (id bigint PRIMARY KEY)")
    assert await db.execute("INSERT INTO submitted_laps VALUES ($1)", [minimum_id]) == 1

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
    for lower_bound in (minimum_id, minimum_id + 3):
        await require_rejection(db.fetch_one(User, QUERY, [lower_bound, null_note]))
    await require_rejection(db.fetch_all(User, QUERY, args, max_rows=2))
    await require_rejection(db.fetch_page(User, QUERY, args, max_rows=2))
    for read in (db.fetch_all, db.fetch_page):
        assert await read(User, QUERY, args, max_rows=100_000)
        await require_rejection(read(User, QUERY, args, max_rows=100_001))
    assert await db.fetch_all(User, QUERY, [minimum_id + 3, null_note], max_rows=0) == []
    output.write_bytes(page)
    for row in users:
        print(row.id, row.display_name, repr(row.note))


if __name__ == "__main__":
    asyncio.run(check_postgres(Path(sys.argv[1])))
