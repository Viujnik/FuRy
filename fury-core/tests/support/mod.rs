#![allow(dead_code)]

use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema, SchemaRegistry};
use std::sync::Arc;

// Frozen on d68ecb5. The first eight bytes of the cache count its models.
pub const ROW_JSON: &str = r#"{"name":"Row","fields":[{"name":"id","field_type":"Int64","nullable":false},{"name":"qty","field_type":"Int64","nullable":false}]}"#;
pub const ROW_CACHE: &[u8] = b"\x01\0\0\0\0\0\0\0\x03\0\0\0\0\0\0\0Row\
    \x02\0\0\0\0\0\0\0\x02\0\0\0\0\0\0\0id\x03\0\0\0\0\
    \x03\0\0\0\0\0\0\0qty\x03\0\0\0\0";

pub const ROW_FRAMES: [&[u8]; 3] = [
    ID42,
    b"\x11\0\0\0F\x03\x02id\x01\x56\x03qty\x01\x10",
    b"\x11\0\0\0F\x03\x03qty\x01\x10\x02id\x01\x56",
];

pub fn row_models() -> [Arc<ModelSchema>; 5] {
    let new = ModelSchema::new(
        "Row",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("qty", FieldType::Int64, false),
        ],
    );
    let json: ModelSchema = serde_json::from_str(ROW_JSON).unwrap();
    let binary = bincode::deserialize(&ROW_CACHE[8..]).unwrap();
    let registered = SchemaRegistry::new();
    registered.register_in_memory(json.clone(), false).unwrap();
    let imported = SchemaRegistry::new();
    imported.import_cache(ROW_CACHE).unwrap();
    [
        Arc::new(new),
        Arc::new(json),
        Arc::new(binary),
        registered.get("Row").unwrap(),
        imported.get("Row").unwrap(),
    ]
}

pub const ID42: &[u8] = include_bytes!("../fixtures/v2-id42.fury");
pub const NESTED: &[u8] = include_bytes!("../fixtures/v2-nested.fury");

pub fn schema(fields: &[(&str, FieldType, bool)]) -> Arc<ModelSchema> {
    Arc::new(ModelSchema::new(
        "WireTest",
        fields
            .iter()
            .map(|(name, ty, nullable)| FieldSchema::new(*name, ty.clone(), *nullable))
            .collect(),
    ))
}

pub fn id_schema() -> Arc<ModelSchema> {
    schema(&[("id", FieldType::Int64, false)])
}

// Independent encoding of the frame envelope. Fixtures contain manually specified payloads.
pub fn raw_frame(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut bytes = vec![0, 0, 0, 0, b'F', 2];
    for (name, value) in entries {
        bytes.push(name.len().try_into().unwrap());
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(&u32::try_from(value.len()).unwrap().to_le_bytes());
        bytes.extend_from_slice(value);
    }
    let size = bytes.len() as u32;
    bytes[..4].copy_from_slice(&size.to_le_bytes());
    bytes
}
