# fury-core

The Rust crate provides schema definitions, the wire codec, and record and page validation. For SQL queries, use the separate [PostgreSQL adapter](../fury-postgres/README.md).

The [tested workspace](../docs/readiness/evidence/2A.md) resolves serde_json 1.0.157 for core tests and benchmarks. Registry import uses bincode 1.3.3 and the fixed-width limits below. The codec uses chrono 0.4.45 for date and time values.

```sh
cargo run --locked -p fury-example-roundtrip
cargo doc --locked --open --no-deps -p fury-core
```

## Restoring a model

`ModelSchema::new` and direct Serde deserialization build the same name index once from the ordered fields. JSON and bincode store only `name` and `fields`. For a valid model, `field_index` returns the zero-based slot and `find_field` borrows the descriptor. Both return `None` on a miss. Names are case-sensitive.

Use direct deserialization for trusted data. Structural errors come from the deserializer. Unknown JSON keys are ignored. Call `validate()` for semantic errors. A duplicate name resolves to its last slot until validation returns `InvalidSchema`. Even an invalid descriptor can allocate index keys during decoding.

For registry bytes, `SchemaRegistry::import_cache` checks the fixed-width bincode layout before deserialization. The limits are 4 MiB, 4,096 models, 4,096 fields per model, 1–255 UTF-8 bytes per name and type depth 16 from root depth zero. Import validates the complete set before publication. Failed validation during registration or import preserves the prior entries and revision. [Restoration tests](tests/registry_limits.rs) · [Tested versions and results](../docs/readiness/evidence/1A.md)

## Memory registration and snapshot export

Start with `SchemaRegistry::default()` for an empty registry. The legacy `new()` can read `.fury_registry.bin` from the working directory. Cloning a registry shares its live state. Use `insert` for replacement or `insert_stable` to reject a change in field order, name, type or nullability under an existing model ID. Both consume a model and return `Result<()>`. Success advances the shared revision once, even for an identical model. At saturation `revision()` returns `None` and callers must refresh their lookups. Invalid input, a stable conflict or a new ID at capacity returns `InvalidSchema` with the old map and revision intact.

The 4,194,304-byte ceiling applies to one serialized artifact. A registry can hold more after separate imports or inserts. Capture the sorted `Arc` values once, then select and encode outside the read lock. A later replacement leaves this capture readable. This example rejects unknown IDs and lets the encoder reject repeated names.

```rust
use fury_core::{
    error::{FuryError, Result},
    schema::registry::{ModelSchema, SchemaRegistry},
};

fn export_selected(registry: &SchemaRegistry, ids: &[&str]) -> Result<Vec<u8>> {
    let snapshot = registry.get_all_schemas();
    if ids.len() > snapshot.len() {
        return Err(FuryError::InvalidSchema("too many requested model IDs".into()));
    }
    let selected = ids.iter().map(|&id| {
        snapshot.binary_search_by_key(&id, |schema| schema.name())
            .map(|index| snapshot[index].as_ref())
            .map_err(|_| FuryError::SchemaNotFound(id.into()))
    }).collect::<Result<Vec<_>>>()?;
    SchemaRegistry::encode_schemas(selected)
}

fn main() -> Result<()> {
    let registry = SchemaRegistry::default();
    registry.insert_stable(ModelSchema::new("Order", vec![]))?;
    registry.insert(ModelSchema::new("Internal", vec![]))?;
    let bytes = export_selected(&registry, &["Order"])?;
    let reader = SchemaRegistry::default();
    reader.import_cache(&bytes)?;
    assert_eq!(reader.list_models(), ["Order"]);
    Ok(())
}
```

An export failure leaves successful memory changes in place. For all-or-error bundle publication, stage changes in a private registry. Have one publisher write the bytes to a temporary file in a private new version directory, flush and sync it, then rename it within that directory. Verify the complete manifest before switching the version pointer. Keep the prior bundle on failure. Import a bundle into a fresh registry because `import_cache` atomically adds or replaces entries and retains unrelated ones.

The legacy `register_in_memory(schema, stable)` still selects the same memory policies. On native targets both cache methods reject encoding errors before changing memory. Required write failure returns `InvalidSchema` and preserves the previous state. Optional write failure logs and publishes in memory, so the file can be stale. The unit-returning `register` reports errors through diagnostics. On wasm32 optional registration skips I/O and required persistence fails. [Boundary tests and tested versions](../docs/readiness/evidence/1B.md)

## Record lifecycle

Define a `ModelSchema` with named, typed fields and top-level nullability. Create a `BinaryRecord`, write fields, and call `finish()` before exporting bytes. `from_raw_bytes(Vec<u8>, &schema)` takes ownership of a complete frame, validates known fields, and indexes offsets without materializing their values.

`get_field_bytes` borrows a known field's encoded payload from the frame. `get_field_value` decodes it into an owned value. Use `update_field` to edit a finished record, then call `finish()` again. Edits preserve retained unknown fields and can compact the frame into a new buffer. Language bindings and the HTTP demo copy data at their own boundaries.

## Wire format

Each v3 frame carries its field names, so a reader can open one record independently and preserve unfamiliar fields through an edit. `PageWriter` joins frames into a bounded page. PostgreSQL, MongoDB and ClickHouse use this same writer. `PageReader` borrows the page and visits its frames without reconstructing a list of records.

Large pages repeat field names. The [order-feed benchmark](../benches/README.md#http-and-peak-memory) measures the cost of that layout against schema-first and column-oriented formats. Single-record edits and schema evolution have their own [wire tests](tests/wire_contract.rs).

A complete record containing only `id: Int64 = 42` looks like this:

```text
0b 00 00 00 | 46 03 | 02 69 64 | 01 | 56
```

The first four bytes give its total size, 11. Next come the letter F, version 3, the length and bytes of the name `id`, the payload length, and the encoded integer. A payload of 255 bytes or more uses the length marker 255 followed by a little-endian u32. A page is a sequence of these frames. An empty page occupies zero bytes.

The caller supplies the schema. Marker 0 means null and 1 introduces a full-width value. Integers have shorter forms. Signed values use ZigZag (`0 → 0`, `−1 → 1`, `1 → 2`). A magnitude from 0 through 251 fits directly in one marker, magnitude plus two. Markers 254 and 255 introduce two or four little-endian bytes of the unsigned or ZigZag value when this saves space. Otherwise the writer uses marker 1 and the original integer at its declared width. Thus 42 uses one byte and the largest Int64 uses nine including its marker. For strings, bytes and opaque objects, markers 2 through 255 encode byte lengths through 253. Longer values use marker 1 and a u32 length. Lists and maps use a u32 count and individually marked elements. Date counts days, DateTime counts microseconds, and UUID occupies 16 payload bytes.

The reader accepts v2 frames. An untouched record retains the original bytes. After editing, the writer emits v3 and retains unknown fields. Upgrade readers before enabling the new writer. The experimental FP page from the development branch has been removed. A change to an existing field’s type needs a coordinated schema migration. [Frame parser](src/encoder/frame.rs) · [Value encoding](src/encoder/value.rs) · [Compatibility fixtures and checks](tests/wire_contract.rs)

The default limits are 16 MiB per frame, 4,096 fields, 100,000 values and a nesting depth of 16. Bound the incoming HTTP body before buffering it.
