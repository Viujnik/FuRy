use super::row_limit;
use crate::{
    encoder::{
        row::{append_projected_row, ProjectedValue},
        DecodeLimits,
    },
    error::{FuryError, Result},
    schema::registry::{FieldSchema, ModelSchema},
};

/// Builds a bounded v3 page from a database cursor or in-memory rows.
pub struct PageWriter<'a> {
    schema: &'a ModelSchema,
    limits: &'a DecodeLimits,
    remaining_rows: usize,
    bytes: Vec<u8>,
}

impl<'a> PageWriter<'a> {
    pub fn new(schema: &'a ModelSchema, max_rows: usize, limits: &'a DecodeLimits) -> Result<Self> {
        schema.validate()?;
        if schema.fields_count() > limits.max_fields {
            return Err(FuryError::Encoding("page exceeds field limit".into()));
        }
        Ok(Self {
            schema,
            limits,
            remaining_rows: row_limit(schema, max_rows, limits),
            bytes: Vec::new(),
        })
    }

    pub fn remaining_rows(&self) -> usize {
        self.remaining_rows
    }

    pub fn len_bytes(&self) -> usize {
        self.bytes.len()
    }

    /// Append exactly one row. On failure, the previous bytes and remaining
    /// row budget stay intact.
    pub fn push<'value>(
        &mut self,
        value_at: impl FnMut(&FieldSchema) -> Result<ProjectedValue<'value>>,
    ) -> Result<()> {
        let remaining = self
            .remaining_rows
            .checked_sub(1)
            .ok_or_else(|| FuryError::Encoding("page row limit exceeded".into()))?;
        append_projected_row(&mut self.bytes, self.schema, self.limits, value_at)?;
        self.remaining_rows = remaining;
        Ok(())
    }

    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}
