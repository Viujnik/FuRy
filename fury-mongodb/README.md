# FuRy for MongoDB

Compile a FuRy schema and call `fetch_page` with a Rust driver collection, a filter, and an ordered sort. The query requests only the fields in the schema. It includes `_id` as a tiebreaker when the caller leaves it out of the sort. Supply indexed sorts and filters for large datasets. An existing BSON document sequence uses `encode_documents` with the same schema and limits.

This experimental Rust adapter accepts flat scalar projections. An empty field list, empty name, dotted name, leading dollar sign, NUL or unsupported type returns `Projection` before dispatch. BSON Int32 and Int64 use checked conversion into the declared integer width. Unsigned values must be nonnegative and fit in a BSON signed integer. BSON DateTime supplies milliseconds since the Unix epoch, encoded as UTC microseconds. The adapter also accepts Boolean, Double, String, generic Binary, UUID subtype with exactly 16 bytes and ObjectId as hexadecimal text. Missing nullable fields and explicit null both encode as null. Missing required fields return `Missing`. Incompatible values return `Type`.

The effective row limit is the minimum of the requested count, the collection limit and the total-value budget divided by the field count. For a valid projection, zero returns an empty page without issuing a find. A positive limit goes to MongoDB with the projection and sort. The server may have more matches. The local `encode_documents` iterator instead returns `Rows` on the first excess document. Oversized source values return `Size`. The core writer reports framing and aggregate budget errors through `Wire`. With default limits the page holds at most 100,000 scalar values and 16 MiB including headers.

The caller supplies the collection and controls connection settings and deadlines. The driver reports failures through `Driver`. On error the cursor and private page are dropped. No partial bytes are returned. Server cleanup can be asynchronous. The [3C tests](../docs/readiness/evidence/3C.md) observed cursor release and a successful follow-up on MongoDB 8.0.40 with driver 3.10.2.

```sh
cargo test --locked -p fury-mongodb
FURY_TEST_MONGODB_URI=mongodb://127.0.0.1:27017/ \
  cargo test --locked -p fury-mongodb --test contract -- --ignored
cargo run --locked --release -p fury-example-mongodb-laps -- all 1500
```

The live test uses a disposable MongoDB instance. The [laps example](../examples/rust/mongodb/laps) compares in-memory encoders with BSON and JSON. Use the MongoDB driver for writes and transactions. The FuRy adapter is exposed from Rust.

The [tested graph](../docs/readiness/evidence/2A.md) uses MongoDB driver 3.10.2 with pin-project-lite 0.2.19 in the async dependencies. The laps example directly uses serde_json 1.0.157 for its comparison. Live projection tests ran against MongoDB 8.0.40.
