//! Encode complete rows into framed pages.

use super::{
    frame::{finish_frame, length_size, write_entry_header, HEADER},
    value::{checked_variable_size, write_blob, ValueType},
    DecodeLimits,
};
use crate::{
    error::{FuryError, Result},
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};

/// Values supplied by a row source. Text and bytes can borrow from a driver row.
pub enum ProjectedValue<'value> {
    Owned(ValueType),
    Text(&'value str),
    Bytes(&'value [u8]),
}

trait FrameValue {
    fn valid_for(&self, field: &FieldSchema) -> bool;
    fn measure(&self, limits: &DecodeLimits) -> Option<(usize, usize)>;
    fn append_to(&self, page: &mut Vec<u8>);
}

impl FrameValue for ValueType {
    fn valid_for(&self, field: &FieldSchema) -> bool {
        (!self.is_none() || field.is_nullable()) && self.matches_type(field.field_type(), 0)
    }

    fn measure(&self, limits: &DecodeLimits) -> Option<(usize, usize)> {
        self.encoded_size(limits)
    }

    fn append_to(&self, page: &mut Vec<u8>) {
        self.write_to(page);
    }
}

impl FrameValue for ProjectedValue<'_> {
    fn valid_for(&self, field: &FieldSchema) -> bool {
        match self {
            Self::Owned(value) => value.valid_for(field),
            Self::Text(_) => *field.field_type() == FieldType::String,
            Self::Bytes(_) => *field.field_type() == FieldType::Bytes,
        }
    }

    fn measure(&self, limits: &DecodeLimits) -> Option<(usize, usize)> {
        match self {
            Self::Owned(value) => value.encoded_size(limits),
            Self::Text(text) => Some((checked_variable_size(text.len())?, 1)),
            Self::Bytes(bytes) => Some((checked_variable_size(bytes.len())?, 1)),
        }
    }

    fn append_to(&self, page: &mut Vec<u8>) {
        match self {
            Self::Owned(value) => value.write_to(page),
            Self::Text(text) => write_blob(page, text.as_bytes()),
            Self::Bytes(bytes) => write_blob(page, bytes),
        }
    }
}

/// Append one frame using owned values. On error the prefix stays intact.
///
/// The byte limit applies to the whole output and field/value limits apply to
/// this frame. Use [super::page::PageWriter] for an aggregate page row limit.
pub fn append_row(
    page: &mut Vec<u8>,
    schema: &ModelSchema,
    limits: &DecodeLimits,
    value_at: impl FnMut(&FieldSchema) -> Result<ValueType>,
) -> Result<()> {
    append_frame(page, schema, limits, value_at)
}

/// Append a frame, borrowing large values from the source until the copy into
/// the final frame. An error leaves the earlier frames intact.
///
/// Like [append_row], this helper leaves the aggregate row limit to the caller.
pub fn append_projected_row<'value>(
    page: &mut Vec<u8>,
    schema: &ModelSchema,
    limits: &DecodeLimits,
    value_at: impl FnMut(&FieldSchema) -> Result<ProjectedValue<'value>>,
) -> Result<()> {
    append_frame(page, schema, limits, value_at)
}

fn append_frame<V: FrameValue>(
    page: &mut Vec<u8>,
    schema: &ModelSchema,
    limits: &DecodeLimits,
    mut value_at: impl FnMut(&FieldSchema) -> Result<V>,
) -> Result<()> {
    let start = page.len();
    let max = limits.max_frame_bytes.min(u32::MAX as usize);
    if schema.fields_count() > limits.max_fields {
        return Err(invalid("page exceeds field limit"));
    }
    if HEADER > max.saturating_sub(start) {
        return Err(FuryError::Encoding("page exceeds byte limit".into()));
    }
    page.resize(start + HEADER, 0);
    let mut remaining = limits.max_total_values;
    let result = schema.fields().iter().try_for_each(|field| {
        let value = value_at(field)?;
        if field.name().len() > 255 || !value.valid_for(field) {
            return Err(invalid(&format!("invalid field '{}'", field.name())));
        }
        let (len, values) = value
            .measure(limits)
            .ok_or_else(|| invalid("field exceeds value limit"))?;
        remaining = remaining
            .checked_sub(values)
            .ok_or_else(|| invalid("record exceeds value limit"))?;
        let header_len = 1 + field.name().len() + length_size(len);
        if header_len > max - page.len() || len > max - page.len() - header_len {
            return Err(FuryError::Encoding("page exceeds byte limit".into()));
        }
        write_entry_header(page, field.name().as_bytes(), len);
        value.append_to(page);
        Ok(())
    });
    if let Err(error) = result {
        page.truncate(start);
        return Err(error);
    }
    finish_frame(&mut page[start..]);
    Ok(())
}

fn invalid(message: &str) -> FuryError {
    FuryError::InvalidSchema(message.into())
}
