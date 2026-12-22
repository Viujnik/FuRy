use super::{BinaryRecord, Location, HEADER_SIZE};
use crate::{
    encoder::{
        frame::{finish_frame, length_size, write_entry_header},
        value::ValueType,
    },
    error::{FuryError, Result},
};
use std::collections::HashMap;

impl BinaryRecord {
    /// Writes a field while the record is open for editing.
    pub fn set_field(&mut self, name: &str, value: ValueType) -> Result<()> {
        if self.finished {
            return Err(FuryError::BufferAlreadyFinished);
        }
        self.update_field(name, value)
    }

    /// Writes a field, opening a finished record on success.
    /// Validation failure leaves the existing data and finished state intact.
    pub fn update_field(&mut self, name: &str, value: ValueType) -> Result<()> {
        let index = self
            .schema
            .field_index(name)
            .ok_or_else(|| FuryError::FieldNotFound {
                field: name.into(),
                schema: self.schema.name().into(),
            })?;
        let field = &self.schema.fields()[index];
        if (value.is_none() && !field.is_nullable()) || !value.matches_type(field.field_type(), 0) {
            return Err(FuryError::TypeMismatch {
                field: name.into(),
                expected: field.field_type().to_string().into(),
                actual: "wrong value variant, nullability, depth or temporal precision".into(),
            });
        }
        if name.len() > u8::MAX as usize {
            return Err(FuryError::Encoding(
                "field names can contain at most 255 bytes".into(),
            ));
        }
        let (len, values) = value.encoded_size(&self.limits).ok_or_else(|| {
            FuryError::Encoding("field exceeds the configured value budget".into())
        })?;
        let previous = self.offsets.get(index, name).unwrap_or_default();
        let is_new = previous.entry == 0;
        let entry_len = 1 + name.len() + length_size(len);
        let max_bytes = self.limits.max_frame_bytes.min(u32::MAX as usize);
        let size_error = || FuryError::Encoding("record exceeds the configured byte budget".into());
        let entry_len = entry_len.checked_add(len).ok_or_else(size_error)?;
        let live_fields = self.live_fields + usize::from(is_new);
        let live_bytes = (self.live_bytes - previous.encoded_len(name.len()))
            .checked_add(entry_len)
            .filter(|size| *size <= max_bytes)
            .ok_or_else(size_error)?;
        let live_values = self.live_values - previous.values as usize;
        if live_fields > self.limits.max_fields
            || values > self.limits.max_total_values - live_values
        {
            return Err(FuryError::Encoding(
                "record exceeds the configured field or value budget".into(),
            ));
        }

        // Byte and value preflights are complete. Compact obsolete entries
        // before appending when keeping them would exceed the frame budget.
        if self.finished
            && !self.has_dead_entries
            && !is_new
            && entry_len > self.buffer.capacity() - self.buffer.len()
        {
            self.close_gap(previous);
        } else if entry_len > max_bytes - self.buffer.len() {
            self.offsets.remove(index, name);
            self.compact(live_bytes - entry_len);
        } else {
            self.has_dead_entries |= !is_new;
        }
        let entry = self.buffer.len() as u32;
        write_entry_header(&mut self.buffer, name.as_bytes(), len);
        let start = self.buffer.len() as u32;
        value.write_to(&mut self.buffer);
        self.offsets.insert(
            Some(index),
            name,
            Location {
                entry,
                start,
                len: len as u32,
                values: values as u32,
            },
        );
        self.live_bytes = live_bytes;
        self.live_values = live_values + values;
        self.live_fields = live_fields;
        self.finished = false;
        Ok(())
    }

    /// Finalizes a record. An edit can compact previous entries without re-encoding any retained field.
    pub fn finish(&mut self) -> Result<&[u8]> {
        if self.finished {
            return Err(FuryError::BufferAlreadyFinished);
        }
        if self.live_bytes > self.limits.max_frame_bytes {
            return Err(FuryError::Encoding(
                "record exceeds the configured byte budget".into(),
            ));
        }
        if self.has_dead_entries {
            self.compact(self.live_bytes);
        }
        finish_frame(&mut self.buffer);
        self.finished = true;
        Ok(&self.buffer)
    }

    // Reclaim one obsolete entry before an edit would grow an otherwise compact buffer.
    fn close_gap(&mut self, old: Location) {
        let end = old.start as usize + old.len as usize;
        let gap = end - old.entry as usize;
        self.buffer.copy_within(end.., old.entry as usize);
        self.buffer.truncate(self.buffer.len() - gap);
        for slot in self
            .offsets
            .dense
            .iter_mut()
            .chain(self.offsets.sparse.iter_mut().flat_map(HashMap::values_mut))
        {
            if slot.entry > old.entry {
                slot.entry -= gap as u32;
                slot.start -= gap as u32;
            }
        }
    }

    // Each location currently points into the old frame. Disjoint live entry
    // ranges remain valid while copying, and their positions are rewritten in place.
    fn compact(&mut self, capacity: usize) {
        let mut entries: Vec<_> = self
            .offsets
            .dense
            .iter_mut()
            .filter(|slot| slot.entry != 0)
            .chain(self.offsets.sparse.iter_mut().flat_map(HashMap::values_mut))
            .collect();
        entries.sort_unstable_by_key(|location| location.entry);
        if self.buffer[5] != 2 {
            let mut write = HEADER_SIZE;
            for location in entries {
                let entry = location.entry as usize;
                let (start, len) = location.coordinates();
                let end = start + len;
                if write != entry {
                    self.buffer.copy_within(entry..end, write);
                }
                location.entry = write as u32;
                location.start = (write + (start - entry)) as u32;
                write += end - entry;
            }
            self.buffer.truncate(write);
            self.has_dead_entries = false;
            return;
        }
        let mut buffer = Vec::with_capacity(capacity);
        buffer.extend_from_slice(&[0; HEADER_SIZE]);
        for location in entries {
            let entry = location.entry as usize;
            let name_len = usize::from(self.buffer[entry]);
            let name = &self.buffer[entry + 1..entry + 1 + name_len];
            let (start, len) = location.coordinates();
            location.entry = buffer.len() as u32;
            write_entry_header(&mut buffer, name, len);
            location.start = buffer.len() as u32;
            buffer.extend_from_slice(&self.buffer[start..start + len]);
        }
        self.buffer = buffer;
        self.has_dead_entries = false;
    }

    /// Opens a finished record for editing.
    pub fn reopen(&mut self) {
        self.finished = false;
    }
}
