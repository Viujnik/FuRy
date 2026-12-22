#![allow(dead_code)]

use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema};
use std::sync::Arc;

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
