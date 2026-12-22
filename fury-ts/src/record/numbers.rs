use super::{MAX_SAFE_INTEGER, WasmRecord};
use fury_core::{encoder::value::ValueType, schema::field::FieldType};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
impl WasmRecord {
    /// Retrieves a numeric field value as an `f64` (JavaScript's native number type).
    #[wasm_bindgen(js_name = getNumber)]
    pub fn get_number(&self, field_name: &str) -> Result<JsValue, JsValue> {
        match self.decode(field_name)? {
            ValueType::None => Ok(JsValue::NULL),
            ValueType::Int8(v) => Ok((v as f64).into()),
            ValueType::Int16(v) => Ok((v as f64).into()),
            ValueType::Int32(v) => Ok((v as f64).into()),
            ValueType::Int64(v) if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&v) => {
                Ok((v as f64).into())
            }
            ValueType::UInt8(v) => Ok((v as f64).into()),
            ValueType::UInt16(v) => Ok((v as f64).into()),
            ValueType::UInt32(v) => Ok((v as f64).into()),
            ValueType::UInt64(v) if v <= MAX_SAFE_INTEGER as u64 => Ok((v as f64).into()),
            ValueType::Int64(_) | ValueType::UInt64(_) => Err(JsValue::from_str(
                "integer exceeds the safe Number range; use getBigInt",
            )),
            ValueType::Float32(v) => Ok((v as f64).into()),
            ValueType::Float64(v) => Ok(v.into()),
            other => Err(JsValue::from_str(&format!(
                "Field '{field_name}' holds {other:?}, not a number"
            ))),
        }
    }

    /// Updates a numeric field, automatically repacking the underlying binary layout.
    #[wasm_bindgen(js_name = setNumber)]
    pub fn set_number(&mut self, field_name: &str, value: f64) -> Result<(), JsValue> {
        let field = self.field_schema(field_name)?;
        let integer_range = match field.field_type() {
            FieldType::Int8 => Some((f64::from(i8::MIN), f64::from(i8::MAX))),
            FieldType::Int16 => Some((f64::from(i16::MIN), f64::from(i16::MAX))),
            FieldType::Int32 => Some((f64::from(i32::MIN), f64::from(i32::MAX))),
            FieldType::Int64 => Some((-MAX_SAFE_INTEGER as f64, MAX_SAFE_INTEGER as f64)),
            FieldType::UInt8 => Some((0.0, f64::from(u8::MAX))),
            FieldType::UInt16 => Some((0.0, f64::from(u16::MAX))),
            FieldType::UInt32 => Some((0.0, f64::from(u32::MAX))),
            FieldType::UInt64 => Some((0.0, MAX_SAFE_INTEGER as f64)),
            _ => None,
        };
        if let Some((min, max)) = integer_range
            && (value.fract() != 0.0 || !(min..=max).contains(&value))
        {
            let exceeds_safe_range = match field.field_type() {
                FieldType::Int64 => value < min || value > max,
                FieldType::UInt64 => value > max,
                _ => false,
            };
            if value.is_finite() && exceeds_safe_range {
                return Err(JsValue::from_str(
                    "integer exceeds the safe Number range; use setBigInt",
                ));
            }
            return Err(JsValue::from_str("invalid integer or out of range"));
        }
        let typed = match field.field_type() {
            FieldType::Int8 => ValueType::Int8(value as i8),
            FieldType::Int16 => ValueType::Int16(value as i16),
            FieldType::Int32 => ValueType::Int32(value as i32),
            FieldType::Int64 => ValueType::Int64(value as i64),
            FieldType::UInt8 => ValueType::UInt8(value as u8),
            FieldType::UInt16 => ValueType::UInt16(value as u16),
            FieldType::UInt32 => ValueType::UInt32(value as u32),
            FieldType::UInt64 => ValueType::UInt64(value as u64),
            FieldType::Float32 if value.is_finite() && !(value as f32).is_finite() => {
                return Err(JsValue::from_str("number exceeds the Float32 range"));
            }
            FieldType::Float32 => ValueType::Float32(value as f32),
            FieldType::Float64 => ValueType::Float64(value),
            other => {
                return Err(JsValue::from_str(&format!(
                    "Cannot write number into '{field_name}' of type {other:?}"
                )));
            }
        };
        self.set_field(field_name, typed)
    }

    /// Reads an exact signed or unsigned 64-bit integer.
    #[wasm_bindgen(js_name = getBigInt, unchecked_return_type = "bigint | null")]
    pub fn get_big_int(&self, field_name: &str) -> Result<JsValue, JsValue> {
        let field = self.field_schema(field_name)?;
        if !matches!(field.field_type(), FieldType::Int64 | FieldType::UInt64) {
            return Err(JsValue::from_str(
                "getBigInt requires an Int64 or UInt64 field",
            ));
        }
        match self.decode(field_name)? {
            ValueType::Int64(value) => Ok(js_sys::BigInt::from(value).into()),
            ValueType::UInt64(value) => Ok(js_sys::BigInt::from(value).into()),
            ValueType::None => Ok(JsValue::NULL),
            _ => Err(JsValue::from_str("invalid 64-bit value")),
        }
    }

    /// Writes a bigint after checking the complete signed or unsigned range.
    #[wasm_bindgen(js_name = setBigInt)]
    pub fn set_big_int(
        &mut self,
        field_name: &str,
        #[wasm_bindgen(unchecked_param_type = "bigint")] value: JsValue,
    ) -> Result<(), JsValue> {
        if !value.is_bigint() {
            return Err(JsValue::from_str("setBigInt requires a bigint"));
        }
        let value = value.unchecked_into::<js_sys::BigInt>();
        let typed = match self.field_schema(field_name)?.field_type() {
            FieldType::Int64 => i64::try_from(value).map(ValueType::Int64),
            FieldType::UInt64 => u64::try_from(value).map(ValueType::UInt64),
            _ => {
                return Err(JsValue::from_str(
                    "setBigInt requires an Int64 or UInt64 field",
                ));
            }
        }
        .map_err(|_| JsValue::from_str("bigint outside the field's 64-bit integer range"))?;
        self.set_field(field_name, typed)
    }
}
