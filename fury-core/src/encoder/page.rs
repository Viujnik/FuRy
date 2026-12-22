//! Bounded traversal of a page of v2/v3 frames.

mod write;

pub use write::PageWriter;

use super::{
    frame::{FrameField, FrameReader},
    row::ProjectedValue,
    value::ValueType,
    DecodeLimits,
};
use crate::{
    error::{FuryError, Result},
    schema::registry::ModelSchema,
};

/// Reads one frame at a time and shares a field budget across the page.
pub struct PageReader<'data, 'limits> {
    rest: &'data [u8],
    limits: &'limits DecodeLimits,
    rows_left: usize,
    fields_left: usize,
}

impl<'data, 'limits> PageReader<'data, 'limits> {
    pub fn new(
        bytes: &'data [u8],
        schema: &ModelSchema,
        max_rows: usize,
        limits: &'limits DecodeLimits,
    ) -> Result<Self> {
        if bytes.len() > limits.max_frame_bytes {
            return Err(invalid("page exceeds byte limit"));
        }
        Ok(Self {
            rest: bytes,
            limits,
            rows_left: row_limit(schema, max_rows, limits),
            fields_left: limits.max_total_values,
        })
    }

    pub fn next_frame(&mut self) -> Result<Option<PageFrame<'_, 'data, 'limits>>> {
        if self.rest.is_empty() {
            return Ok(None);
        }
        if self.rows_left == 0 {
            return Err(invalid("page exceeds row limit"));
        }
        let size = self
            .rest
            .first_chunk::<4>()
            .ok_or_else(|| invalid("truncated frame length"))?;
        let (frame, tail) = self
            .rest
            .split_at_checked(u32::from_le_bytes(*size) as usize)
            .ok_or_else(|| invalid("invalid frame length"))?;
        let frame = FrameReader::new(frame, self.limits)?;
        self.rest = tail;
        self.rows_left -= 1;
        Ok(Some(PageFrame {
            frame,
            fields_left: &mut self.fields_left,
        }))
    }
}

/// Borrows the page budget until the current frame has been visited.
pub struct PageFrame<'page, 'data, 'limits> {
    frame: FrameReader<'data, 'limits>,
    fields_left: &'page mut usize,
}

/// A field read using a scalar projection. Unknown fields still use page budget.
pub enum ScalarField<'data> {
    Unknown,
    Known {
        index: usize,
        value: ProjectedValue<'data>,
    },
}

impl<'data> PageFrame<'_, 'data, '_> {
    pub fn next_field<'field>(
        &mut self,
        schema: &'field ModelSchema,
    ) -> Result<Option<FrameField<'field>>>
    where
        'data: 'field,
    {
        let field = self.frame.next_field(schema)?;
        if field.is_some() {
            self.charge_field()?;
        }
        Ok(field)
    }

    /// Validate and read a scalar field in one pass. Text and bytes borrow the page.
    pub fn next_scalar<'field>(
        &mut self,
        schema: &'field ModelSchema,
    ) -> Result<Option<ScalarField<'field>>>
    where
        'data: 'field,
    {
        let Some((field, decoded)) = self.frame.read_field::<true>(schema)? else {
            return Ok(None);
        };
        self.charge_field()?;
        let Some(index) = field.index else {
            return Ok(Some(ScalarField::Unknown));
        };
        let value = if let Some(text) = field.text {
            ProjectedValue::Text(text)
        } else if let Some(bytes) = field.blob() {
            ProjectedValue::Bytes(bytes)
        } else {
            // A validated text or binary field with no blob is null.
            ProjectedValue::Owned(decoded.unwrap_or(ValueType::None))
        };
        Ok(Some(ScalarField::Known { index, value }))
    }

    fn charge_field(&mut self) -> Result<()> {
        *self.fields_left = self
            .fields_left
            .checked_sub(1)
            .ok_or_else(|| invalid("page exceeds field limit"))?;
        Ok(())
    }
}

fn row_limit(schema: &ModelSchema, requested: usize, limits: &DecodeLimits) -> usize {
    requested
        .min(limits.max_collection_items)
        .min(limits.max_total_values / schema.fields_count().max(1))
}

fn invalid(reason: &str) -> FuryError {
    FuryError::InvalidSchema(reason.into())
}
