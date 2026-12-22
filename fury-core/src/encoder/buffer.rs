use super::frame::{length_size, FrameReader, HEADER as HEADER_SIZE};
use super::limits::DecodeLimits;
use super::value::ValueType;
use crate::error::{FuryError, Result};
use crate::schema::registry::ModelSchema;
use std::collections::HashMap;
use std::sync::Arc;

mod edit;

const DENSE_INDEX_LIMIT: usize = 4096;

// A frame fits in a u32. A value consumes at least one byte, so its nested
// value count also fits. Entry offset zero belongs to the header.
#[derive(Clone, Copy, Default)]
struct Location {
    entry: u32,
    start: u32,
    len: u32,
    values: u32,
}

impl Location {
    // Canonical size, including when the original entry came from a v2 frame.
    fn encoded_len(self, name_len: usize) -> usize {
        if self.entry == 0 {
            0
        } else {
            1 + name_len + length_size(self.len as usize) + self.len as usize
        }
    }

    fn coordinates(self) -> (usize, usize) {
        (self.start as usize, self.len as usize)
    }
}

struct Locations {
    // Common known fields share the schema's name index without copying names.
    dense: Vec<Location>,
    sparse: Option<HashMap<Box<str>, Location>>,
}

impl Locations {
    fn new(schema: &ModelSchema, limits: &DecodeLimits) -> Self {
        Self {
            dense: vec![
                Location::default();
                schema
                    .fields_count()
                    .min(limits.max_fields)
                    .min(DENSE_INDEX_LIMIT)
            ],
            sparse: None,
        }
    }

    fn get(&self, index: usize, name: &str) -> Option<Location> {
        let location = self
            .dense
            .get(index)
            .or_else(|| self.sparse.as_ref()?.get(name))?;
        (location.entry != 0).then_some(*location)
    }

    fn insert(&mut self, index: Option<usize>, name: &str, value: Location) -> Option<Location> {
        if let Some(slot) = index.and_then(|i| self.dense.get_mut(i)) {
            let previous = std::mem::replace(slot, value);
            (previous.entry != 0).then_some(previous)
        } else {
            self.sparse
                .get_or_insert_with(HashMap::new)
                .insert(name.into(), value)
        }
    }

    fn remove(&mut self, index: usize, name: &str) {
        if let Some(slot) = self.dense.get_mut(index) {
            *slot = Location::default();
        } else if let Some(sparse) = &mut self.sparse {
            sparse.remove(name);
        }
    }
}

/// A typed record holding a contiguous FuRy frame.
///
/// Raw field bytes borrow the frame. Typed reads materialize a value.
/// ```text
/// [u32 LE frame size]['F'][3] ([u8 name length][name][encoded length][value])*
/// ```
pub struct BinaryRecord {
    schema: Arc<ModelSchema>,
    buffer: Vec<u8>,
    offsets: Locations,
    finished: bool,
    has_dead_entries: bool,
    limits: DecodeLimits,
    // Current fields, excluding entries a later update superseded.
    live_bytes: usize,
    live_values: usize,
    live_fields: usize,
}

impl BinaryRecord {
    /// Starts an empty record with the default wire budgets.
    #[must_use]
    pub fn new(schema: Arc<ModelSchema>) -> Self {
        Self::new_with_limits(schema, DecodeLimits::default())
    }

    /// Starts an empty record with explicit wire budgets.
    #[must_use]
    pub fn new_with_limits(schema: Arc<ModelSchema>, limits: DecodeLimits) -> Self {
        let estimated = schema
            .fields()
            .iter()
            .take(limits.max_fields.min(DENSE_INDEX_LIMIT))
            .map(|field| {
                2 + field.name().len().min(u8::MAX as usize)
                    + 1
                    + field.field_type().fixed_size().unwrap_or(8)
            })
            .sum::<usize>();
        let mut buffer = Vec::with_capacity(
            (estimated + HEADER_SIZE)
                .min(limits.max_frame_bytes)
                .min(64 * 1024),
        );
        buffer.extend_from_slice(&[0; HEADER_SIZE]);
        let offsets = Locations::new(&schema, &limits);
        Self {
            schema,
            buffer,
            offsets,
            finished: false,
            has_dead_entries: false,
            limits,
            live_bytes: HEADER_SIZE,
            live_values: 0,
            live_fields: 0,
        }
    }

    /// Borrows an encoded field payload for a field in the reader's schema.
    #[must_use]
    pub fn get_field_bytes(&self, name: &str) -> Option<&[u8]> {
        let (start, len) = self.get_field_offset(name)?;
        Some(&self.buffer[start..start + len])
    }

    /// Decodes a field according to the reader's schema. Missing fields return
    /// None. Explicit nil in a nullable field returns Some(ValueType::None).
    #[must_use]
    pub fn get_field_value(&self, name: &str) -> Option<ValueType> {
        let index = self.schema.field_index(name)?;
        let (start, len) = self.offsets.get(index, name)?.coordinates();
        ValueType::from_bytes_with_limits(
            &self.buffer[start..start + len],
            self.schema.fields()[index].field_type(),
            &self.limits,
        )
    }

    /// Returns the current offset and length for a field in the reader's schema.
    pub fn get_field_offset(&self, name: &str) -> Option<(usize, usize)> {
        let index = self.schema.field_index(name)?;
        Some(self.offsets.get(index, name)?.coordinates())
    }

    /// Returns a finished frame with the original received bytes or current edits.
    pub fn as_bytes(&self) -> Result<&[u8]> {
        if !self.finished {
            return Err(FuryError::BufferNotFinished);
        }
        Ok(&self.buffer)
    }

    /// Parses one complete FuRy frame using the default limits.
    pub fn from_raw_bytes(data: Vec<u8>, schema: &Arc<ModelSchema>) -> Result<Self> {
        Self::from_raw_bytes_with_limits(data, schema, DecodeLimits::default())
    }

    /// Parses one frame under explicit limits and validates known values
    /// without materializing them. Unknown values are opaque.
    pub fn from_raw_bytes_with_limits(
        data: Vec<u8>,
        schema: &Arc<ModelSchema>,
        limits: DecodeLimits,
    ) -> Result<Self> {
        let mut reader = FrameReader::new(&data, &limits)?;
        let mut offsets = Locations::new(schema, &limits);
        let mut live_fields = 0;
        let mut live_values = 0;
        let legacy = data[5] == 2;
        let mut live_bytes = if legacy { HEADER_SIZE } else { data.len() };
        let mut has_dead_entries = legacy;
        while let Some(field) = reader.next_field(schema)? {
            let location = Location {
                entry: field.entry as u32,
                start: field.start as u32,
                len: field.payload.len() as u32,
                values: field.values as u32,
            };
            if let Some(previous) = offsets.insert(field.index, field.name, location) {
                has_dead_entries = true;
                live_values -= previous.values as usize;
                live_bytes -= previous.encoded_len(field.name.len());
            } else {
                live_fields += 1;
            }
            live_values += field.values;
            if legacy {
                live_bytes += location.encoded_len(field.name.len());
            }
        }
        Ok(Self {
            buffer: data,
            offsets,
            schema: Arc::clone(schema),
            finished: true,
            has_dead_entries,
            limits,
            live_bytes,
            live_values,
            live_fields,
        })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    #[must_use]
    pub fn schema(&self) -> &Arc<ModelSchema> {
        &self.schema
    }

    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.finished
    }
}
