use crate::abi::{AbiResult, FURY_INVALID_ARGUMENT, FURY_INVALID_FRAME, FurySlice};
use chrono::{DateTime, Duration, NaiveDate};
use fury_core::{
    encoder::{row::ProjectedValue, value::ValueType},
    schema::field::FieldType,
};
use uuid::Uuid;

pub const FURY_MISSING: u32 = 0;
pub const FURY_NULL: u32 = 1;
pub const FURY_PRESENT: u32 = 2;
const EPOCH: NaiveDate = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();

/// Input cell. The caller supplies its scalar type.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FuryCell {
    pub bits: [u64; 2],
    pub bytes: FurySlice,
    pub state: u32,
}

/// Result cell. String and byte slices use offsets in FuryPageView.input.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FuryDecodedCell {
    pub bits: [u64; 2],
    pub offset: usize,
    pub len: usize,
    pub state: u32,
}

/// # Safety
/// A nonempty string or byte slice must remain readable for the call.
pub unsafe fn input_value(
    cell: &FuryCell,
    ty: &FieldType,
    bytes_left: &mut usize,
) -> AbiResult<ValueType> {
    match cell.state {
        FURY_NULL => return Ok(ValueType::None),
        FURY_PRESENT => {}
        _ => return Err(FURY_INVALID_ARGUMENT),
    }
    let [low, high] = cell.bits;
    let signed = low as i64;
    let invalid = FURY_INVALID_ARGUMENT;
    macro_rules! narrow {
        ($ty:ty, $variant:ident, $value:expr) => {
            ValueType::$variant(<$ty>::try_from($value).map_err(|_| invalid)?)
        };
    }
    Ok(match ty {
        FieldType::Int8 => narrow!(i8, Int8, signed),
        FieldType::Int16 => narrow!(i16, Int16, signed),
        FieldType::Int32 => narrow!(i32, Int32, signed),
        FieldType::Int64 => ValueType::Int64(signed),
        FieldType::UInt8 => narrow!(u8, UInt8, low),
        FieldType::UInt16 => narrow!(u16, UInt16, low),
        FieldType::UInt32 => narrow!(u32, UInt32, low),
        FieldType::UInt64 => ValueType::UInt64(low),
        FieldType::Float32 => {
            ValueType::Float32(f32::from_bits(u32::try_from(low).map_err(|_| invalid)?))
        }
        FieldType::Float64 => ValueType::Float64(f64::from_bits(low)),
        FieldType::Bool if low <= 1 => ValueType::Bool(low == 1),
        FieldType::String | FieldType::Bytes => {
            // SAFETY: the cell's storage remains readable for this call.
            let bytes = unsafe { input_bytes(cell, bytes_left)? };
            if *ty == FieldType::String {
                ValueType::String(std::str::from_utf8(bytes).map_err(|_| invalid)?.into())
            } else {
                ValueType::Bytes(bytes.to_vec())
            }
        }
        FieldType::Date => {
            let days = i32::try_from(signed).map_err(|_| invalid)?;
            ValueType::Date(
                EPOCH
                    .checked_add_signed(Duration::days(i64::from(days)))
                    .ok_or(invalid)?,
            )
        }
        FieldType::DateTime => ValueType::DateTime(
            DateTime::from_timestamp_micros(signed)
                .ok_or(invalid)?
                .naive_utc(),
        ),
        FieldType::Uuid => {
            let mut bytes = [0; 16];
            bytes[..8].copy_from_slice(&low.to_le_bytes());
            bytes[8..].copy_from_slice(&high.to_le_bytes());
            ValueType::Uuid(Uuid::from_bytes(bytes))
        }
        _ => return Err(invalid),
    })
}

pub(crate) unsafe fn projected_input<'value>(
    cell: &'value FuryCell,
    ty: &FieldType,
    bytes_left: &mut usize,
) -> AbiResult<ProjectedValue<'value>> {
    if cell.state == FURY_PRESENT {
        match ty {
            FieldType::String => {
                // SAFETY: the writer consumes the view during this native call.
                let bytes = unsafe { input_bytes(cell, bytes_left)? };
                return Ok(ProjectedValue::Text(
                    std::str::from_utf8(bytes).map_err(|_| FURY_INVALID_ARGUMENT)?,
                ));
            }
            FieldType::Bytes => {
                // SAFETY: the writer consumes the view during this native call.
                return Ok(ProjectedValue::Bytes(unsafe {
                    input_bytes(cell, bytes_left)?
                }));
            }
            _ => {}
        }
    }
    // SAFETY: the scalar descriptor remains live for the call.
    unsafe { input_value(cell, ty, bytes_left) }.map(ProjectedValue::Owned)
}

unsafe fn input_bytes<'value>(
    cell: &'value FuryCell,
    bytes_left: &mut usize,
) -> AbiResult<&'value [u8]> {
    // SAFETY: the caller maintains the cell's storage for the resulting borrow.
    let bytes = unsafe { cell.bytes.borrow(*bytes_left)? };
    *bytes_left -= bytes.len();
    Ok(bytes)
}

pub(crate) fn output_value(value: ProjectedValue<'_>, input: &[u8]) -> AbiResult<FuryDecodedCell> {
    let mut cell = FuryDecodedCell {
        state: FURY_PRESENT,
        ..Default::default()
    };
    let value = match value {
        ProjectedValue::Owned(value) => value,
        ProjectedValue::Text(text) => return output_blob(cell, text.as_bytes(), input),
        ProjectedValue::Bytes(bytes) => return output_blob(cell, bytes, input),
    };
    cell.bits[0] = match value {
        ValueType::None => {
            cell.state = FURY_NULL;
            0
        }
        ValueType::Int8(n) => i64::from(n) as u64,
        ValueType::Int16(n) => i64::from(n) as u64,
        ValueType::Int32(n) => i64::from(n) as u64,
        ValueType::Int64(n) => n as u64,
        ValueType::UInt8(n) => u64::from(n),
        ValueType::UInt16(n) => u64::from(n),
        ValueType::UInt32(n) => u64::from(n),
        ValueType::UInt64(n) => n,
        ValueType::Float32(n) => u64::from(n.to_bits()),
        ValueType::Float64(n) => n.to_bits(),
        ValueType::Bool(b) => u64::from(b),
        ValueType::Date(d) => (d - EPOCH).num_days() as u64,
        ValueType::DateTime(d) => d.and_utc().timestamp_micros() as u64,
        ValueType::Uuid(uuid) => {
            let bytes = uuid.as_bytes();
            cell.bits[1] = u64::from_le_bytes(bytes[8..].try_into().unwrap());
            u64::from_le_bytes(bytes[..8].try_into().unwrap())
        }
        _ => return Err(FURY_INVALID_FRAME),
    };
    Ok(cell)
}

fn output_blob(mut cell: FuryDecodedCell, blob: &[u8], input: &[u8]) -> AbiResult<FuryDecodedCell> {
    // FrameReader produced the slice from this page. Keep an offset so the
    // owned result can move independently of the borrowed input.
    cell.offset = (blob.as_ptr() as usize)
        .checked_sub(input.as_ptr() as usize)
        .ok_or(FURY_INVALID_FRAME)?;
    cell.len = blob.len();
    if input
        .get(cell.offset..)
        .is_none_or(|rest| rest.len() < cell.len)
    {
        return Err(FURY_INVALID_FRAME);
    }
    Ok(cell)
}
