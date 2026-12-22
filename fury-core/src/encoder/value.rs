use chrono::{NaiveDate, NaiveDateTime, Timelike};
use uuid::Uuid;

use super::limits::HARD_MAX_DEPTH;
use crate::schema::field::FieldType;

mod decode;
mod encode;

pub(super) use decode::read_blob;
pub(super) use encode::{checked_variable_size, write_blob};

// Null marker for optional fields.
const FLAG_NONE: u8 = 0x00;

/// Value-present marker for optional fields.
const FLAG_SOME: u8 = 0x01;

/// Maximum recursion depth for nested types (List, Map, Object).
/// Prevents stack overflow from malicious or deeply nested data.
const MAX_DEPTH: usize = HARD_MAX_DEPTH;

/// Unix epoch (1970-01-01) as a compile-time constant.
const UNIX_EPOCH: NaiveDate = match NaiveDate::from_ymd_opt(1970, 1, 1) {
    Some(date) => date,
    None => unreachable!(),
};

// Codes 0 and 1 retain their v2 meanings. For an integer, codes 2..=253
// carry a small value directly. The two remaining codes shorten larger words.
fn zigzag(value: i64) -> u64 {
    ((value as u64) << 1) ^ ((value >> 63) as u64)
}

fn integer_tag(magnitude: u64, width: usize) -> (u8, usize) {
    if magnitude <= 251 {
        (magnitude as u8 + 2, 0)
    } else if width > 2 && magnitude <= u16::MAX.into() {
        (254, 2)
    } else if width > 4 && magnitude <= u32::MAX.into() {
        (255, 4)
    } else {
        (FLAG_SOME, width)
    }
}

/// A dynamically-typed value that can be serialized to/from binary format.
///
/// Supports primitive types (integers, floats, bool), strings, bytes,
/// dates, UUIDs, and nested collections (List, Map, Object).
///
/// # Binary Format
///
/// Each value is prefixed with a flag byte:
/// - `0x00` (FLAG_NONE) — null value
/// - `0x01` (FLAG_SOME) — full-width present value
/// - `0x02..=0xff` — short integer or blob as determined by the schema
///
/// # Zero-Copy Access
///
/// When stored in `BinaryRecord`, field bytes can be accessed directly
/// via `get_field_bytes()` without deserialization, enabling ultra-fast
/// read operations for cases where only raw bytes are needed.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueType {
    None,
    Int8(i8),
    Int16(i16),
    Int32(i32),
    Int64(i64),
    UInt8(u8),
    UInt16(u16),
    UInt32(u32),
    UInt64(u64),
    Float32(f32),
    Float64(f64),
    Bool(bool),
    String(String),
    Bytes(Vec<u8>),
    DateTime(NaiveDateTime),
    Date(NaiveDate),
    Uuid(Uuid),
    List(Vec<ValueType>),
    Map(Vec<(ValueType, ValueType)>),
    Object(Vec<u8>),
}

impl ValueType {
    /// Returns `true` if this value is `None`.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Checks the variant, nesting limit and lossless temporal representation.
    /// Collection element nullability is not represented by FieldType in v2.
    pub fn matches_type(&self, ty: &FieldType, depth: usize) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        match (self, ty) {
            (Self::None, _) => true,
            (Self::DateTime(value), FieldType::DateTime) => {
                // Chrono can represent nanoseconds and leap seconds, while wire v2
                // stores ordinary epoch microseconds. Never silently change a
                // record field when the original value cannot be reconstructed.
                let nanos = value.nanosecond();
                nanos < 1_000_000_000 && nanos.is_multiple_of(1_000)
            }
            (Self::Int8(_), FieldType::Int8)
            | (Self::Int16(_), FieldType::Int16)
            | (Self::Int32(_), FieldType::Int32)
            | (Self::Int64(_), FieldType::Int64)
            | (Self::UInt8(_), FieldType::UInt8)
            | (Self::UInt16(_), FieldType::UInt16)
            | (Self::UInt32(_), FieldType::UInt32)
            | (Self::UInt64(_), FieldType::UInt64)
            | (Self::Float32(_), FieldType::Float32)
            | (Self::Float64(_), FieldType::Float64)
            | (Self::Bool(_), FieldType::Bool)
            | (Self::String(_), FieldType::String)
            | (Self::Bytes(_), FieldType::Bytes)
            | (Self::Date(_), FieldType::Date)
            | (Self::Uuid(_), FieldType::Uuid)
            | (Self::Object(_), FieldType::Object(_)) => true,
            (Self::List(items), FieldType::List(inner)) => {
                items.iter().all(|v| v.matches_type(inner, depth + 1))
            }
            (Self::Map(items), FieldType::Map(key, value)) => items
                .iter()
                .all(|(k, v)| k.matches_type(key, depth + 1) && v.matches_type(value, depth + 1)),
            _ => false,
        }
    }
}
