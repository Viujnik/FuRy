"""Check packaged Python and WASM, TypeScript output and shared wire frames."""

import argparse
import asyncio
from datetime import datetime, timezone
import importlib.util
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
from uuid import UUID

import fury


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
MODELS = ROOT / "fury-py/tests/interop/interop_models.py"
UUID_MODEL = HERE / "fixtures/uuid_model.py"
WASM_TESTS = ROOT / "fury-ts/tests/interop"


def generate(cli, cwd):
    cwd.mkdir()
    (cwd / MODELS.name).write_text("raise RuntimeError('imported the wrong models')\n")
    subprocess.run(
        [cli, "generate", "-f", "python", "-t", "ts", "-s", MODELS, "-d", "out"],
        cwd=cwd, env={**os.environ, "FURY_PYTHON": sys.executable}, check=True,
    )
    return {path.name: path.read_bytes() for path in (cwd / "out").iterdir()}


def load_fixture(name, source):
    spec = importlib.util.spec_from_file_location(name, source)
    models = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = models
    spec.loader.exec_module(models)
    return models


def fields(n, text, active):
    encoded = text.encode("utf-8")
    return {
        "id": b"\x01" + struct.pack("<q", n),
        "text": bytes([len(encoded) + 2]) + encoded,
        "active": b"\x01" + bytes([int(active)]),
        "note": b"\x00",
    }


def encode_frame(entries):
    body = bytearray()
    for name, value in entries.items():
        name = name.encode("ascii")
        body.extend(bytes([len(name)]) + name + bytes([len(value)]) + value)
    return struct.pack("<I", len(body) + 6) + b"F\x03" + body


def decode_fields(frame):
    assert len(frame) == struct.unpack_from("<I", frame)[0] and frame[4:6] == b"F\x03"
    entries = {}
    pos = 6
    while pos < len(frame):
        n = frame[pos]
        name = frame[pos + 1 : pos + 1 + n].decode("utf-8")
        pos += n + 1
        length = frame[pos]
        pos += 1
        if length == 255:
            length = struct.unpack_from("<I", frame, pos)[0]
            pos += 4
        assert length and pos + length <= len(frame) and name not in entries
        entries[name] = frame[pos : pos + length]
        pos += length
    return entries


def unsigned_registry(model_name="Unsigned"):
    def name(s):
        return struct.pack("<Q", len(s)) + s.encode("ascii")

    # FieldType discriminants for UInt64 and UInt8 in the fixed-width cache.
    return b"".join([
        struct.pack("<Q", 1), name(model_name), struct.pack("<Q", 2),
        name("total"), struct.pack("<IB", 7, 0), name("count"), struct.pack("<IB", 4, 0),
    ])


async def select_message(model):
    db = fury.FuryDB.connect(os.environ["FURY_TEST_DATABASE_URL"])
    row = await db.fetch_one(
        model, "SELECT $1::bigint AS id, $2::text AS text, true AS active, NULL::text AS note",
        [2**53 + 1, "Café"],
    )
    assert (row.id, row.text, row.active, row.note) == (2**53 + 1, "Café", True, None)
    nullable_text = await db.fetch_one(
        model, "SELECT 42::bigint AS id, 'Café'::text AS text, true AS active, $1 AS note",
        [fury.SqlNull(str)],
    )
    assert nullable_text.note is None
    invalid_cast = "SELECT CAST($1 AS BIGINT) AS id, 'Café'::text AS text, true AS active, NULL::text AS note"
    try:
        await db.fetch_page(model, invalid_cast, ["test-parameter-keep-private"])
    except RuntimeError as error:
        assert str(error) == "Database failure: PostgreSQL rejected the request (SQLSTATE 22P02)"
    else:
        raise AssertionError("an invalid cast unexpectedly succeeded")
    missing_id = "SELECT NULL::bigint AS id, 'Café'::text AS text, true AS active, NULL::text AS note"
    for read in (db.fetch_one, db.fetch_all, db.fetch_page):
        try:
            await read(model, missing_id)
        except TypeError as error:
            assert "'id'" in str(error)
        else:
            raise AssertionError("a required field accepted SQL NULL")
    try:
        await db.fetch_one(model, "SELECT $1::timestamp", [datetime(2026, 11, 20, tzinfo=timezone.utc)])
    except ValueError as error:
        assert "timezone-naive" in str(error)
    else:
        raise AssertionError("SQL binding lost timezone information")
    return row.to_bytes()


async def check_model_identity():
    first = type("Order", (fury.BaseModel,), {"__module__": "billing", "__annotations__": {"amount": int}})
    second = type("Order", (fury.BaseModel,), {"__module__": "shipping", "__annotations__": {"city": str}})
    db = fury.FuryDB.connect(os.environ["FURY_TEST_DATABASE_URL"])
    assert (await db.fetch_one(first, "SELECT 42::bigint AS amount", None)).amount == 42
    assert (await db.fetch_all(second, "SELECT 'Oslo'::text AS city", None))[0].city == "Oslo"
    assert decode_fields(await db.fetch_page(first, "SELECT 42::bigint AS amount")) == {
        "amount": b"\x56",
    }
    query = "SELECT n::bigint AS amount FROM generate_series(1, 3) AS n ORDER BY n"
    assert [row.amount for row in await db.fetch_all(first, query, max_rows=3)] == [1, 2, 3]
    for sql, actual in [("SELECT 1::bigint AS amount WHERE false", 0), (query, 3)]:
        try:
            await db.fetch_one(first, sql)
        except ValueError as error:
            assert f"Query returned {actual} rows" in str(error)
        else:
            raise AssertionError("fetch_one accepted the wrong cardinality")
    try:
        await db.fetch_all(first, query, max_rows=2)
    except ValueError as error:
        assert "row limit" in str(error)
    else:
        raise AssertionError("fetch_all accepted an oversized result")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    parser.add_argument("work", type=Path)
    parser.add_argument("--postgres", action="store_true")
    args = parser.parse_args()
    assert Path(fury.__file__).resolve().is_relative_to(Path(sys.prefix).resolve())
    run = args.work / "consumer"
    outputs = generate(args.cli, run)
    assert set(outputs) == {"message.ts", "summary.ts", ".fury_registry.bin"}
    assert outputs == generate(args.cli, args.work / "repeat"), "code or registry differs between builds"

    named = args.work / "named"
    named.mkdir()
    source = named / "models.py"
    source.write_text(
        'from fury import BaseModel\n'
        'class Order(BaseModel):\n'
        '    __fury_schema_id__ = "billing.v1.Order"\n'
        '    amount: int\n'
        'class Order(BaseModel):\n'
        '    __fury_schema_id__ = "shipping.v1.Order"\n'
        '    city: str\n'
    )
    generate_cmd = [args.cli, "generate", "-f", "python", "-t", "ts", "-s", source]
    env = {**os.environ, "FURY_PYTHON": sys.executable}
    subprocess.run([*generate_cmd, "-d", "out"], cwd=named, env=env, check=True)
    for namespace in ("billing", "shipping"):
        code = (named / "out" / f"{namespace}.v1.order.ts").read_text()
        assert f"new $FuryWasmRecord('{namespace}.v1.Order', buffer)" in code
        assert "export class Order {" in code
    source.write_text(source.read_text().replace("shipping.v1.Order", "billing.v1.Order"))
    failure = subprocess.run([*generate_cmd, "-d", "duplicate"], cwd=named, env=env, capture_output=True, text=True)
    assert failure.returncode != 0 and "duplicate schema ID" in failure.stderr
    assert not (named / "duplicate").exists()

    quiet = args.work / "no-cache"
    quiet.mkdir()
    survivor = quiet / "survivor.py"
    survivor.write_text("from fury import BaseModel\nclass Survivor(BaseModel):\n    value: int\n")
    env = {key: value for key, value in os.environ.items() if key != "FURY_EMIT_MODELS"}
    subprocess.run([sys.executable, "-I", survivor], cwd=quiet, env=env, check=True)
    assert not (quiet / ".fury_registry.bin").exists(), "runtime import wrote a registry file"
    subprocess.run([sys.executable, "-I", survivor], cwd=run, env={**env, "FURY_EMIT_MODELS": "1"}, check=True)
    cache = run / ".fury_registry.bin"
    before = cache.read_bytes()
    subprocess.run(
        [args.cli, "generate", "-f", "python", "-t", "ts", "-s", MODELS, "-d", "."],
        cwd=run, env={**os.environ, "FURY_PYTHON": sys.executable}, check=True,
    )
    assert cache.read_bytes() == before, "in-place generation lost unrelated schemas"

    failed = args.work / "unwritable-cache"
    failed.mkdir()
    (failed / ".fury_registry.bin").mkdir()
    failure = subprocess.run(
        [args.cli, "generate", "-f", "python", "-t", "ts", "-s", MODELS, "-d", "out"],
        cwd=failed, env={**os.environ, "FURY_PYTHON": sys.executable},
        capture_output=True, text=True,
    )
    assert failure.returncode != 0 and "save registry" in failure.stderr
    assert not (failed / "out").exists()

    os.chdir(run)
    models = load_fixture("fixture_models", MODELS)
    try:
        class Ambiguous(fury.BaseModel):
            payload: int | str
    except TypeError:
        pass
    else:
        raise AssertionError("ambiguous union silently chose one wire type")
    try:
        type("A" * 256, (fury.BaseModel,), {"__annotations__": {"id": int}})
    except ValueError:
        pass
    else:
        raise AssertionError("registry accepted a model name beyond the cache limit")

    expected = fields(2**53 + 1, "Café", True)
    frame = asyncio.run(select_message(models.Message)) if args.postgres else encode_frame(expected)
    if args.postgres:
        asyncio.run(check_model_identity())
    assert decode_fields(frame) == expected
    Path("message.bin").write_bytes(frame)
    Path("unsigned.registry").write_bytes(unsigned_registry())
    Path("replacement.registry").write_bytes(unsigned_registry("Message"))
    shutil.copy(ROOT / "fury-core/tests/fixtures/v2-id42.fury", "golden.fury")
    shutil.copy(WASM_TESTS / "consumer.ts", "consumer.ts")
    shutil.copy(WASM_TESTS / "interop.cjs", "interop.cjs")
    subprocess.run(
        [args.cli, "generate", "-f", "python", "-t", "ts", "-s", UUID_MODEL, "-d", "uuid"],
        env={**os.environ, "FURY_PYTHON": sys.executable}, check=True,
    )
    identity_model = load_fixture("fixture_uuid", UUID_MODEL).Identity
    initial_id = UUID("6ba7b810-9dad-11d1-80b4-00c04fd430c8")
    next_id = UUID("4f70454b-9f7f-4e42-a989-04db03961136")
    Path("identity.bin").write_bytes(identity_model(id=initial_id, previous=None).to_bytes())

    # Install the same npm tarball a consumer would receive.
    (run / "package.json").write_text('{"name":"fury-consumer","version":"0.0.0","private":true}\n')
    pack = subprocess.check_output(
        ["npm", "pack", "--ignore-scripts", "--json", args.work / "wasm"], text=True,
    )
    tarball = json.loads(pack)[0]["filename"]
    subprocess.run(["npm", "install", "--no-audit", "--no-fund", "--ignore-scripts",
                    f"@fury/wasm-core@file:{tarball}"], check=True)
    compiler = args.work / "tooling/node_modules/typescript/bin/tsc"
    subprocess.run(["node", compiler, "--strict", "--target", "ES2022", "--module", "commonjs",
                    "--lib", "ES2022,DOM,ESNext.Disposable", "--outDir", "js", "consumer.ts"], check=True)
    subprocess.run(["node", "interop.cjs"], check=True)
    subprocess.run(["node", WASM_TESTS / "interop_web.mjs", args.work / "web"], check=True)
    updated = Path("updated.bin").read_bytes()
    assert decode_fields(updated) == fields(-(2**53 + 1), "updated ✓", False)
    restored = models.Message.from_bytes(updated)
    assert (restored.id, restored.text, restored.active, restored.note) == (
        -(2**53 + 1), "updated ✓", False, None,
    )
    identity = identity_model.from_bytes(Path("identity-updated.bin").read_bytes())
    assert (identity.id, identity.previous) == (next_id, initial_id)
    print("Binding conformance passed" + (" with PostgreSQL" if args.postgres else ""))


if __name__ == "__main__":
    main()
