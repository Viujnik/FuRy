# FuRy for MongoDB

Compile a FuRy schema and call `fetch_page` with a Rust driver collection, a filter, and an ordered sort. The query requests only the fields in the schema. It includes `_id` as a tiebreaker when the caller leaves it out of the sort. Supply indexed sorts and filters for large datasets. An existing BSON document sequence uses `encode_documents` with the same schema and limits.

The adapter covers scalar projections, including integers representable in BSON, string and binary fields, booleans, doubles, timestamps, UUID binary subtypes and ObjectId as text. Nullable fields map either missing or explicit null to null. Missing required fields and incompatible values fail the page.

```sh
cargo test --locked -p fury-mongodb
FURY_TEST_MONGODB_URI=mongodb://127.0.0.1:27017/ \
  cargo test --locked -p fury-mongodb --test contract -- --ignored
cargo run --locked --release -p fury-example-mongodb-laps -- all 1500
```

The live test uses a disposable MongoDB instance. The [laps example](../examples/rust/mongodb/laps) compares in-memory encoders with BSON and JSON. Use the MongoDB driver for writes and transactions. The FuRy adapter is exposed from Rust.

The [tested graph](../docs/readiness/evidence/2A.md) uses MongoDB driver 3.10.2 with pin-project-lite 0.2.19 in the async dependencies. The laps example directly uses serde_json 1.0.157 for its comparison. Live projection tests ran against MongoDB 8.0.40.
