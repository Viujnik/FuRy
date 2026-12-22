use super::{integer_tag, zigzag, ValueType, FLAG_NONE, FLAG_SOME, UNIX_EPOCH};
use crate::encoder::{limits::DecodeBudget, DecodeLimits};

/// Writes a primitive value (flag + fixed-size data) to the buffer.
macro_rules! write_primitive {
    ($buf:expr, $value:expr) => {{
        $buf.push(FLAG_SOME);
        $buf.extend_from_slice(&$value.to_le_bytes());
    }};
}

fn write_integer(buf: &mut Vec<u8>, magnitude: u64, raw: &[u8]) {
    let (tag, len) = integer_tag(magnitude, raw.len());
    buf.push(tag);
    if tag == FLAG_SOME {
        buf.extend_from_slice(raw);
    } else {
        buf.extend_from_slice(&magnitude.to_le_bytes()[..len]);
    }
}

pub(in crate::encoder) fn write_blob(buf: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.len() <= 253 {
        buf.push(bytes.len() as u8 + 2);
    } else {
        buf.push(FLAG_SOME);
        buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    }
    buf.extend_from_slice(bytes);
}

impl ValueType {
    /// Checks encoded lengths and the materialization budget before accepting a
    /// typed value in a record. This keeps setters and typed reads symmetric.
    pub(crate) fn encoded_size(&self, limits: &DecodeLimits) -> Option<(usize, usize)> {
        let mut budget = DecodeBudget::new(limits);
        let size = self.checked_encoded_size(0, &mut budget)?;
        Some((size, limits.max_total_values - budget.remaining))
    }

    /// Find the size of a typed value while enforcing its type, depth and item budget.
    fn checked_encoded_size(&self, depth: usize, budget: &mut DecodeBudget<'_>) -> Option<usize> {
        budget.consume(depth)?;
        match self {
            Self::String(value) => checked_variable_size(value.len()),
            Self::Bytes(value) | Self::Object(value) => checked_variable_size(value.len()),
            Self::List(items) => {
                if items.len() > budget.limits.max_collection_items
                    || !budget.allows_children(items.len())
                    || items.len() > u32::MAX as usize
                {
                    return None;
                }
                items.iter().try_fold(5usize, |size, item| {
                    size.checked_add(item.checked_encoded_size(depth + 1, budget)?)
                })
            }
            Self::Map(items) => {
                if items.len() > budget.limits.max_collection_items
                    || !budget.allows_children(items.len().checked_mul(2)?)
                    || items.len() > u32::MAX as usize
                {
                    return None;
                }
                items.iter().try_fold(5usize, |size, (key, value)| {
                    size.checked_add(key.checked_encoded_size(depth + 1, budget)?)?
                        .checked_add(value.checked_encoded_size(depth + 1, budget)?)
                })
            }
            _ => Some(self.size()),
        }
    }

    /// Calculates the exact byte size of this value when serialized.
    ///
    /// This is used for buffer pre-allocation to avoid reallocations.
    #[must_use]
    pub fn size(&self) -> usize {
        match self {
            // do not forget about 1 byte for the flag
            Self::None => 1,
            Self::Int8(v) => 1 + integer_tag(zigzag(*v as i64), 1).1,
            Self::UInt8(v) => 1 + integer_tag(*v as u64, 1).1,
            Self::Int16(v) => 1 + integer_tag(zigzag(*v as i64), 2).1,
            Self::UInt16(v) => 1 + integer_tag(*v as u64, 2).1,
            Self::Int32(v) => 1 + integer_tag(zigzag(*v as i64), 4).1,
            Self::UInt32(v) => 1 + integer_tag(*v as u64, 4).1,
            Self::Int64(v) => 1 + integer_tag(zigzag(*v), 8).1,
            Self::UInt64(v) => 1 + integer_tag(*v, 8).1,
            Self::Bool(_) => 2,
            Self::Float32(_) | Self::Date(_) => 5,
            Self::Float64(_) | Self::DateTime(_) => 9,
            Self::Uuid(_) => 17,
            Self::String(s) => blob_size(s.len()),
            Self::Bytes(b) => blob_size(b.len()),
            Self::List(items) => 5 + items.iter().map(|item| item.size()).sum::<usize>(),
            Self::Map(entries) => {
                5 + entries
                    .iter()
                    .map(|(k, v)| k.size() + v.size())
                    .sum::<usize>()
            }
            Self::Object(buffer) => blob_size(buffer.len()),
        }
    }
    /// Serializes this value into a new byte vector.
    ///
    /// This is a convenience method that allocates a new vector.
    /// For better performance, use `write_to()` with a pre-allocated buffer.
    /// This low-level helper does not enforce a schema or resource limits.
    /// DateTime uses microsecond precision; finer fractions and leap-second
    /// representations are normalized here. BinaryRecord rejects such inputs.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(self.size());
        self.write_to(&mut buf);
        buf
    }

    /// Serializes this value into the provided buffer.
    ///
    /// Appends bytes, growing the destination allocation when necessary.
    pub(crate) fn write_to(&self, buf: &mut Vec<u8>) {
        match self {
            Self::None => buf.push(FLAG_NONE),
            Self::Int8(v) => write_integer(buf, zigzag(i64::from(*v)), &v.to_le_bytes()),
            Self::UInt8(v) => write_integer(buf, *v as u64, &v.to_le_bytes()),
            Self::Int16(v) => write_integer(buf, zigzag(i64::from(*v)), &v.to_le_bytes()),
            Self::UInt16(v) => write_integer(buf, *v as u64, &v.to_le_bytes()),
            Self::Int32(v) => write_integer(buf, zigzag(i64::from(*v)), &v.to_le_bytes()),
            Self::UInt32(v) => write_integer(buf, *v as u64, &v.to_le_bytes()),
            Self::Float32(v) => write_primitive!(buf, v),
            Self::Int64(v) => write_integer(buf, zigzag(*v), &v.to_le_bytes()),
            Self::UInt64(v) => write_integer(buf, *v, &v.to_le_bytes()),
            Self::Float64(v) => write_primitive!(buf, v),
            Self::Bool(v) => {
                buf.push(FLAG_SOME);
                buf.push(u8::from(*v));
            }
            Self::DateTime(dt) => {
                buf.push(FLAG_SOME);
                buf.extend_from_slice(&dt.and_utc().timestamp_micros().to_le_bytes());
            }
            Self::Date(d) => {
                buf.push(FLAG_SOME);
                let days = (*d - UNIX_EPOCH).num_days() as i32;
                buf.extend_from_slice(&days.to_le_bytes());
            }
            Self::Uuid(u) => {
                buf.push(FLAG_SOME);
                buf.extend_from_slice(u.as_bytes());
            }
            Self::String(s) => write_blob(buf, s.as_bytes()),
            Self::Bytes(bytes) | Self::Object(bytes) => write_blob(buf, bytes),
            Self::List(items) => {
                buf.push(FLAG_SOME);
                buf.extend_from_slice(&(items.len() as u32).to_le_bytes());
                for item in items {
                    item.write_to(buf);
                }
            }
            Self::Map(entries) => {
                buf.push(FLAG_SOME);
                buf.extend_from_slice(&(entries.len() as u32).to_le_bytes());
                for (key, value) in entries {
                    key.write_to(buf);
                    value.write_to(buf);
                }
            }
        }
    }
}

/// Count the short or extended header for a representable blob.
pub(in crate::encoder) fn checked_variable_size(length: usize) -> Option<usize> {
    if length > u32::MAX as usize {
        return None;
    }
    length.checked_add(if length <= 253 { 1 } else { 5 })
}

fn blob_size(length: usize) -> usize {
    length + if length <= 253 { 1 } else { 5 }
}
