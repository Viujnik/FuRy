use crate::abi::{
    AbiResult, FURY_INVALID_ARGUMENT, FURY_INVALID_SCHEMA, FurySlice, FuryStatus, borrow, boundary,
    init_output,
};
use fury_core::{
    encoder::DecodeLimits,
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};
use std::sync::Arc;

pub const FURY_I64: u32 = 1;
pub const FURY_U64: u32 = 2;
pub const FURY_BOOL: u32 = 3;
pub const FURY_STRING: u32 = 4;
pub const FURY_BYTES: u32 = 5;
pub const FURY_F64: u32 = 6;
pub const FURY_F32: u32 = 7;
pub const FURY_I8: u32 = 8;
pub const FURY_I16: u32 = 9;
pub const FURY_I32: u32 = 10;
pub const FURY_U8: u32 = 11;
pub const FURY_U16: u32 = 12;
pub const FURY_U32: u32 = 13;
pub const FURY_DATE: u32 = 14;
pub const FURY_TIMESTAMP: u32 = 15;
pub const FURY_UUID: u32 = 16;

#[repr(C)]
pub struct FuryField {
    pub name: FurySlice,
    pub kind: u32,
    pub nullable: u32,
}

/// Opaque, immutable schema shared by calls. Its field names are owned by Rust.
pub struct FurySchema {
    pub(crate) model: Arc<ModelSchema>,
    pub(crate) has_blobs: bool,
}

/// Compile a scalar model once. The input names can be freed after this call.
///
/// # Safety
/// `fields` must contain `field_count` initialized descriptors. All nonempty
/// slices must remain readable throughout this call. `output` must be writable
/// and disjoint from the input. Release a successful result with fury_schema_free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_schema_new(
    name: FurySlice,
    fields: *const FuryField,
    field_count: usize,
    output: *mut *mut FurySchema,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: validated by the caller for this call's duration.
        unsafe { init_output(output)? };
        let fields = unsafe { borrow(fields, field_count, DecodeLimits::default().max_fields)? };
        if fields.is_empty() {
            return Err(FURY_INVALID_SCHEMA);
        }
        let model = unsafe { name.borrow(255)? };
        let mut descriptors = Vec::with_capacity(fields.len());
        for field in fields {
            if field.nullable > 1 {
                return Err(FURY_INVALID_SCHEMA);
            }
            let name = unsafe { field.name.borrow(255)? };
            descriptors.push(FieldSchema::new(
                utf8_name(name)?,
                field_type(field.kind).ok_or(FURY_INVALID_SCHEMA)?,
                field.nullable == 1,
            ));
        }
        let schema = ModelSchema::new(utf8_name(model)?, descriptors);
        schema.validate().map_err(|_| FURY_INVALID_SCHEMA)?;
        let has_blobs = schema
            .fields()
            .iter()
            .any(|field| matches!(field.field_type(), FieldType::String | FieldType::Bytes));
        let schema = Box::new(FurySchema {
            model: Arc::new(schema),
            has_blobs,
        });
        // SAFETY: the caller supplies a writable output slot.
        unsafe { output.write(Box::into_raw(schema)) };
        Ok(())
    })
}

fn utf8_name(bytes: &[u8]) -> AbiResult<&str> {
    if bytes.contains(&0) {
        return Err(FURY_INVALID_SCHEMA);
    }
    std::str::from_utf8(bytes).map_err(|_| FURY_INVALID_SCHEMA)
}

/// Release a schema.
///
/// # Safety
/// Pass a live handle from fury_schema_new exactly once or a null pointer.
/// Every call using the handle must have completed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_schema_free(schema: *mut FurySchema) {
    if !schema.is_null() {
        // SAFETY: the caller owns this box and is releasing it once.
        unsafe { drop(Box::from_raw(schema)) };
    }
}

pub(crate) unsafe fn schema_ref<'a>(schema: *const FurySchema) -> AbiResult<&'a FurySchema> {
    if !schema.is_aligned() {
        return Err(FURY_INVALID_ARGUMENT);
    }
    // SAFETY: bounded to the borrow of a live handle guaranteed by the caller.
    unsafe { schema.as_ref() }.ok_or(FURY_INVALID_ARGUMENT)
}

/// # Safety
/// Any non-null, aligned handle must be live for the returned lifetime.
pub unsafe fn model_schema<'a>(schema: *const FurySchema) -> AbiResult<&'a Arc<ModelSchema>> {
    // SAFETY: the caller keeps the schema handle alive.
    Ok(&unsafe { schema_ref(schema)? }.model)
}

pub fn field_type(kind: u32) -> Option<FieldType> {
    Some(match kind {
        FURY_I64 => FieldType::Int64,
        FURY_U64 => FieldType::UInt64,
        FURY_BOOL => FieldType::Bool,
        FURY_STRING => FieldType::String,
        FURY_BYTES => FieldType::Bytes,
        FURY_F64 => FieldType::Float64,
        FURY_F32 => FieldType::Float32,
        FURY_I8 => FieldType::Int8,
        FURY_I16 => FieldType::Int16,
        FURY_I32 => FieldType::Int32,
        FURY_U8 => FieldType::UInt8,
        FURY_U16 => FieldType::UInt16,
        FURY_U32 => FieldType::UInt32,
        FURY_DATE => FieldType::Date,
        FURY_TIMESTAMP => FieldType::DateTime,
        FURY_UUID => FieldType::Uuid,
        _ => return None,
    })
}
