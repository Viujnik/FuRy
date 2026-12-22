//! Rust implementation of the native FuRy ABI.
//!
//! The codec lives in fury-core. This crate converts C-compatible scalars,
//! borrows foreign memory for one call, and owns all exported result buffers.

#![deny(unsafe_op_in_unsafe_fn)]

mod abi;
mod decode;
mod encode;
mod schema;
mod value;

pub use abi::{
    FURY_INTERNAL_ERROR, FURY_INVALID_ARGUMENT, FURY_INVALID_FRAME, FURY_INVALID_SCHEMA, FURY_OK,
    FuryBuffer, FurySlice, FuryStatus, fury_abi_version, fury_buffer_free,
};
pub use decode::{FuryPage, FuryPageView, fury_decode_page, fury_page_free, fury_page_view};
pub use encode::*;
pub use schema::{
    FURY_BOOL, FURY_BYTES, FURY_DATE, FURY_F32, FURY_F64, FURY_I8, FURY_I16, FURY_I32, FURY_I64,
    FURY_STRING, FURY_TIMESTAMP, FURY_U8, FURY_U16, FURY_U32, FURY_U64, FURY_UUID, FuryField,
    FurySchema, fury_schema_free, fury_schema_new,
};
pub use value::{FURY_MISSING, FURY_NULL, FURY_PRESENT, FuryCell, FuryDecodedCell};

/// Rust helpers for composing a native library with additional entry points.
#[doc(hidden)]
pub mod adapter {
    pub use crate::abi::{AbiResult, borrow, boundary, init_output};
    pub use crate::decode::decode_page;
    pub use crate::schema::{field_type, model_schema};
    pub use crate::value::input_value;
}
