import { readFile } from "node:fs/promises";
import { ByteBuffer } from "flatbuffers";
import { decode as readMessagePack } from "@msgpack/msgpack";
import { Decoder } from "cbor-x";
import avro from "avsc";
import { tableFromIPC } from "apache-arrow";

const orders = process.env.QUIZ_DATASET === "orders";
const schemas = JSON.parse(await readFile(new URL("avro.json", import.meta.url), "utf8"));
const profile = schemas[orders ? "orders" : "leaderboard"];
const avroType = avro.Type.forSchema(profile);
const cbor = new Decoder({mapsAsObjects: true, int64AsNumber: true});
const { [profile.items.name]: Row } = await import(orders ? "./flat-js/order.js" : "./flat-js/leader-entry.js");
const { OrderFeed, LeaderFeed } = await import(orders ? "./flat-js/order-feed.js" : "./flat-js/leader-feed.js");
const getPage = orders ? OrderFeed.getRootAsOrderFeed : LeaderFeed.getRootAsLeaderFeed;
const fields = profile.items.fields.map(({name}) => [name, name.replace(/_([a-z])/g, (_, c) => c.toUpperCase())]);

function readFlatBuffers(bytes) {
    const page = getPage(new ByteBuffer(bytes));
    const rows = new Array(page.rowsLength());
    const cursor = new Row();
    for (let i = 0; i < rows.length; i++) {
        const source = page.rows(i, cursor);
        const row = {};
        for (const [name, getter] of fields) {
            const value = source[getter]();
            row[name] = typeof value === "bigint" ? Number(value) : value;
        }
        rows[i] = row;
    }
    return rows;
}

function readArrow(bytes) {
    const table = tableFromIPC(bytes);
    const columns = fields.map(([name]) => [name, table.getChild(name)]);
    return Array.from({length: table.numRows}, (_, index) => {
        const row = {};
        for (const [name, column] of columns) {
            const value = column.get(index);
            row[name] = typeof value === "bigint" ? Number(value) : value;
        }
        return row;
    });
}

export default {
    flatbuffers: readFlatBuffers,
    messagepack: readMessagePack,
    cbor: bytes => cbor.decode(bytes),
    avro: bytes => avroType.fromBuffer(Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength))
        .map(row => ({...row})),
    arrow: readArrow,
};
