use super::{integer_tag, ValueType, FLAG_NONE, FLAG_SOME, UNIX_EPOCH};
use crate::{
    encoder::{limits::DecodeBudget, DecodeLimits},
    schema::field::FieldType,
};
use chrono::{DateTime, NaiveDate};
use uuid::Uuid;

fn short_integer<'a>(tag: u8, data: &'a [u8], ty: &FieldType) -> Option<(ValueType, &'a [u8])> {
    let width = ty.fixed_size()?;
    let (magnitude, rest) = match tag {
        2..=253 => (u64::from(tag - 2), data),
        254 if width > 2 => {
            let (bytes, rest) = data.split_first_chunk::<2>()?;
            (u64::from(u16::from_le_bytes(*bytes)), rest)
        }
        255 if width > 4 => {
            let (bytes, rest) = data.split_first_chunk::<4>()?;
            (u64::from(u32::from_le_bytes(*bytes)), rest)
        }
        _ => return None,
    };
    if integer_tag(magnitude, width).0 != tag {
        return None;
    }
    let signed = (magnitude >> 1) as i64 ^ -((magnitude & 1) as i64);
    let value = match ty {
        FieldType::Int8 => ValueType::Int8(signed as i8),
        FieldType::Int16 => ValueType::Int16(signed as i16),
        FieldType::Int32 => ValueType::Int32(signed as i32),
        FieldType::Int64 => ValueType::Int64(signed),
        FieldType::UInt8 => ValueType::UInt8(magnitude as u8),
        FieldType::UInt16 => ValueType::UInt16(magnitude as u16),
        FieldType::UInt32 => ValueType::UInt32(magnitude as u32),
        FieldType::UInt64 => ValueType::UInt64(magnitude),
        _ => return None,
    };
    Some((value, rest))
}

fn blob_type(ty: &FieldType) -> bool {
    matches!(
        ty,
        FieldType::String | FieldType::Bytes | FieldType::Object(_)
    )
}

/// Borrow a present blob and its unconsumed tail.
pub(in crate::encoder) fn read_blob(
    tag: u8,
    data: &[u8],
    short_values: bool,
) -> Option<(&[u8], &[u8])> {
    match tag {
        FLAG_SOME => {
            let (raw, tail) = data.split_first_chunk::<4>()?;
            tail.split_at_checked(u32::from_le_bytes(*raw) as usize)
        }
        2..=255 if short_values => data.split_at_checked(usize::from(tag - 2)),
        _ => None,
    }
}

impl ValueType {
    /// Deserializes a value from raw bytes according to the expected field type.
    ///
    /// Returns `None` if the bytes are corrupted or don't match the expected type.
    ///
    /// Reads the first value and ignores any remaining bytes.
    pub fn from_bytes(bytes: &[u8], field_type: &FieldType) -> Option<Self> {
        Self::from_bytes_with_rest(bytes, field_type, 0).map(|(value, _)| value)
    }

    /// Decodes exactly one value using explicit limits, before allocating
    /// collections. Each call has an independent value budget.
    pub fn from_bytes_with_limits(
        bytes: &[u8],
        field_type: &FieldType,
        limits: &DecodeLimits,
    ) -> Option<Self> {
        if bytes.len() > limits.max_frame_bytes {
            return None;
        }
        let mut budget = DecodeBudget::new(limits);
        let (value, rest) = Self::decode_rest(bytes, field_type, 0, &mut budget)?;
        rest.is_empty().then_some(value)
    }

    /// Validates one complete value without allocating decoded collections.
    /// Object contents remain opaque: v2 supplies only a schema name, not a resolver.
    pub(crate) fn validate_bytes(
        bytes: &[u8],
        ty: &FieldType,
        budget: &mut DecodeBudget<'_>,
    ) -> bool {
        Self::validated_rest(bytes, ty, 0, budget).is_some_and(|rest| rest.is_empty())
    }

    /// Validate the next encoded value and return the remaining slice without building a value.
    fn validated_rest<'a>(
        bytes: &'a [u8],
        ty: &FieldType,
        depth: usize,
        budget: &mut DecodeBudget<'_>,
    ) -> Option<&'a [u8]> {
        budget.consume(depth)?;
        let (&flag, data) = bytes.split_first()?;
        if flag == FLAG_NONE {
            return Some(data);
        }
        if blob_type(ty) {
            let (bytes, rest) = read_blob(flag, data, budget.short_values)?;
            if matches!(ty, FieldType::String) {
                std::str::from_utf8(bytes).ok()?;
            }
            return Some(rest);
        }
        if flag != FLAG_SOME {
            if !budget.short_values {
                return None;
            }
            return short_integer(flag, data, ty).map(|(_, rest)| rest);
        }
        if let Some(size) = ty.fixed_size() {
            let (raw, rest) = data.split_at_checked(size)?;
            match ty {
                FieldType::Bool if raw[0] > 1 => return None,
                FieldType::Date => {
                    let days = i32::from_le_bytes(raw.try_into().ok()?);
                    // Array width comes from fixed_size above.
                    UNIX_EPOCH.checked_add_signed(chrono::Duration::days(i64::from(days)))?;
                }
                FieldType::DateTime => {
                    DateTime::from_timestamp_micros(i64::from_le_bytes(raw.try_into().ok()?))?;
                }
                _ => {}
            }
            return Some(rest);
        }
        let (raw_len, mut rest) = data.split_at_checked(4)?;
        let count = u32::from_le_bytes(raw_len.try_into().ok()?) as usize;
        match ty {
            FieldType::List(inner) => {
                if count > rest.len()
                    || count > budget.limits.max_collection_items
                    || !budget.allows_children(count)
                {
                    return None;
                }
                for _ in 0..count {
                    rest = Self::validated_rest(rest, inner, depth + 1, budget)?;
                }
                Some(rest)
            }
            FieldType::Map(key, value) => {
                let children = count.checked_mul(2)?;
                if count > rest.len() / 2
                    || count > budget.limits.max_collection_items
                    || !budget.allows_children(children)
                {
                    return None;
                }
                for _ in 0..count {
                    rest = Self::validated_rest(rest, key, depth + 1, budget)?;
                    rest = Self::validated_rest(rest, value, depth + 1, budget)?;
                }
                Some(rest)
            }
            _ => None,
        }
    }

    /// Deserializes a value and returns the remaining bytes.
    ///
    /// This parses multiple values from one borrowed input slice. The tail is
    /// borrowed; decoded strings, bytes and collections still allocate/copy.
    ///
    /// # Arguments
    ///
    /// * `bytes` — raw byte slice to parse
    /// * `field_type` — expected type of the value
    /// * `depth` — current recursion depth (prevents stack overflow)
    ///
    /// # Returns
    ///
    /// * `Some((value, remaining_bytes))` if successful
    /// * `None` if parsing fails or max depth exceeded
    pub fn from_bytes_with_rest<'a>(
        bytes: &'a [u8],
        field_type: &FieldType,
        depth: usize,
    ) -> Option<(Self, &'a [u8])> {
        let limits = DecodeLimits::default();
        let prefix = &bytes[..bytes.len().min(limits.max_frame_bytes)];
        let (value, remaining) =
            Self::decode_rest(prefix, field_type, depth, &mut DecodeBudget::new(&limits))?;
        Some((value, &bytes[prefix.len() - remaining.len()..]))
    }

    /// Decode one budgeted value into owned Rust data and keep the remaining slice.
    pub(crate) fn decode_rest<'a>(
        bytes: &'a [u8],
        field_type: &FieldType,
        depth: usize,
        budget: &mut DecodeBudget<'_>,
    ) -> Option<(Self, &'a [u8])> {
        budget.consume(depth)?;

        let (&flag, data) = bytes.split_first()?;

        if flag == FLAG_NONE {
            return Some((Self::None, data));
        }

        if flag != FLAG_SOME && !blob_type(field_type) {
            if !budget.short_values {
                return None;
            }
            return short_integer(flag, data, field_type);
        }

        match field_type {
            FieldType::Int8 => {
                let (&b, rest) = data.split_first()?;
                Some((Self::Int8(b as i8), rest))
            }
            FieldType::UInt8 => {
                let (&b, rest) = data.split_first()?;
                Some((Self::UInt8(b), rest))
            }
            FieldType::Bool => {
                let (&b, rest) = data.split_first()?;
                if b > 1 {
                    return None;
                }
                Some((Self::Bool(b != 0), rest))
            }
            FieldType::Int16 => {
                let (raw, rest) = data.split_at_checked(2)?;
                Some((Self::Int16(i16::from_le_bytes(raw.try_into().ok()?)), rest))
            }
            FieldType::UInt16 => {
                let (raw, rest) = data.split_at_checked(2)?;
                Some((Self::UInt16(u16::from_le_bytes(raw.try_into().ok()?)), rest))
            }
            FieldType::Int32 => {
                let (raw, rest) = data.split_at_checked(4)?;
                Some((Self::Int32(i32::from_le_bytes(raw.try_into().ok()?)), rest))
            }
            FieldType::UInt32 => {
                let (raw, rest) = data.split_at_checked(4)?;
                Some((Self::UInt32(u32::from_le_bytes(raw.try_into().ok()?)), rest))
            }
            FieldType::Float32 => {
                let (raw, rest) = data.split_at_checked(4)?;
                Some((
                    Self::Float32(f32::from_le_bytes(raw.try_into().ok()?)),
                    rest,
                ))
            }
            FieldType::Int64 => {
                let (raw, rest) = data.split_at_checked(8)?;
                Some((Self::Int64(i64::from_le_bytes(raw.try_into().ok()?)), rest))
            }
            FieldType::UInt64 => {
                let (raw, rest) = data.split_at_checked(8)?;
                Some((Self::UInt64(u64::from_le_bytes(raw.try_into().ok()?)), rest))
            }
            FieldType::Float64 => {
                let (raw, rest) = data.split_at_checked(8)?;
                Some((
                    Self::Float64(f64::from_le_bytes(raw.try_into().ok()?)),
                    rest,
                ))
            }
            FieldType::DateTime => {
                let (raw, rest) = data.split_at_checked(8)?;
                let timestamp = i64::from_le_bytes(raw.try_into().ok()?);
                let dt = DateTime::from_timestamp_micros(timestamp)?.naive_utc();
                Some((Self::DateTime(dt), rest))
            }
            FieldType::Date => {
                let (raw, rest) = data.split_at_checked(4)?;
                let days = i32::from_le_bytes(raw.try_into().ok()?);
                let epoch = NaiveDate::from_ymd_opt(1970, 1, 1)?;
                let date = epoch.checked_add_signed(chrono::Duration::days(days as i64))?;
                Some((Self::Date(date), rest))
            }
            FieldType::Uuid => {
                let (raw, rest) = data.split_at_checked(16)?;
                let uuid = Uuid::from_slice(raw).ok()?;
                Some((Self::Uuid(uuid), rest))
            }
            FieldType::String | FieldType::Bytes | FieldType::Object(_) => {
                let (bytes, rest) = read_blob(flag, data, budget.short_values)?;
                let value = match field_type {
                    FieldType::String => Self::String(std::str::from_utf8(bytes).ok()?.to_owned()),
                    FieldType::Bytes => Self::Bytes(bytes.to_vec()),
                    _ => Self::Object(bytes.to_vec()),
                };
                Some((value, rest))
            }
            FieldType::List(item_type) => {
                let (len_bytes, mut current_data) = data.split_at_checked(4)?;
                let count = u32::from_le_bytes(len_bytes.try_into().ok()?) as usize;
                // Every element needs at least a flag byte. Check before allocation.
                if count > current_data.len()
                    || count > budget.limits.max_collection_items
                    || !budget.allows_children(count)
                {
                    return None;
                }
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    let (item, rest) =
                        Self::decode_rest(current_data, item_type, depth + 1, budget)?;
                    items.push(item);
                    current_data = rest;
                }
                Some((Self::List(items), current_data))
            }
            FieldType::Map(key_type, value_type) => {
                let (len_bytes, mut current_data) = data.split_at_checked(4)?;
                let count = u32::from_le_bytes(len_bytes.try_into().ok()?) as usize;
                // Each key/value pair needs at least two flag bytes.
                let children = count.checked_mul(2)?;
                if count > current_data.len() / 2
                    || count > budget.limits.max_collection_items
                    || !budget.allows_children(children)
                {
                    return None;
                }
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    let (key, rest_after_key) =
                        Self::decode_rest(current_data, key_type, depth + 1, budget)?;
                    let (value, rest_after_value) =
                        Self::decode_rest(rest_after_key, value_type, depth + 1, budget)?;
                    entries.push((key, value));
                    current_data = rest_after_value;
                }
                Some((Self::Map(entries), current_data))
            }
        }
    }
}
