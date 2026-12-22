"""Build every response inside the request process using each format's runtime."""

from importlib import import_module
from io import BytesIO
import json
from pathlib import Path

import cbor2
import fastavro
import flatbuffers
import msgpack
import pyarrow as pa

SCHEMAS = json.loads(Path(__file__).with_name("avro.json").read_text())


def encoders(orders: bool):
    profile = SCHEMAS["orders" if orders else "leaderboard"]
    row = import_module(profile["items"]["name"])
    page = import_module("OrderFeed" if orders else "LeaderFeed")
    fields = [
        (
            field["name"],
            field["type"] != "long",
            getattr(row, "Add" + field["name"].title().replace("_", "")),
        )
        for field in profile["items"]["fields"]
    ]
    text_fields = [name for name, text, _ in fields if text]
    avro = fastavro.parse_schema(profile)
    arrow = pa.schema([
        pa.field(field["name"], pa.int64() if field["type"] == "long" else pa.string(),
                 nullable=isinstance(field["type"], list))
        for field in profile["items"]["fields"]
    ])

    def encode_flatbuffers(rows):
        builder = flatbuffers.Builder(max(64, 48 * len(rows)))
        offsets = []
        for entry in rows:
            text = {
                name: builder.CreateSharedString(entry[name])
                for name in text_fields
                if entry[name] is not None
            }
            row.Start(builder)
            for name, is_text, add in fields:
                if is_text:
                    if name in text:
                        add(builder, text[name])
                else:
                    add(builder, entry[name])
            offsets.append(row.End(builder))
        page.StartRowsVector(builder, len(offsets))
        for offset in reversed(offsets):
            builder.PrependUOffsetTRelative(offset)
        vector = builder.EndVector()
        page.Start(builder)
        page.AddRows(builder, vector)
        builder.Finish(page.End(builder))
        return bytes(builder.Output())

    def encode_avro(rows):
        output = BytesIO()
        fastavro.schemaless_writer(output, avro, rows)
        return output.getvalue()

    def encode_arrow(rows):
        batch = pa.RecordBatch.from_pylist(rows, schema=arrow)
        output = pa.BufferOutputStream()
        with pa.ipc.new_stream(output, arrow) as writer:
            writer.write_batch(batch)
        return output.getvalue().to_pybytes()

    return {
        "flatbuffers": encode_flatbuffers,
        "messagepack": lambda rows: msgpack.packb(rows, use_bin_type=True),
        "cbor": cbor2.dumps,
        "avro": encode_avro,
        "arrow": encode_arrow,
    }
