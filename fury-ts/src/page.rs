use crate::get_global_registry;
use crate::record::MAX_SAFE_INTEGER;
use fury_core::encoder::DecodeLimits;
use fury_core::encoder::value::ValueType;
use fury_core::encoder::{
    page::{PageReader, ScalarField},
    row::ProjectedValue,
};
use fury_core::schema::registry::ModelSchema;
use js_sys::{Array, BigInt, Date, JsString, Object, PropertyDescriptor, Reflect, Uint8Array};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

/// Materializes a registered SQL projection in one call. Each result is an ordinary JS object.
/// Exact integers outside the safe Number range become bigint.
#[wasm_bindgen(js_name = decodePage)]
pub fn decode_page(schema_name: &str, bytes: &Uint8Array, max_rows: f64) -> Result<Array, JsValue> {
    let schema = get_global_registry()
        .get(schema_name)
        .ok_or_else(|| JsValue::from_str("unknown page schema"))?;
    decode_with_schema(&schema, bytes, max_rows, false)
}

pub(crate) fn decode_with_schema(
    schema: &Arc<ModelSchema>,
    bytes: &Uint8Array,
    max_rows: f64,
    exact: bool,
) -> Result<Array, JsValue> {
    let limits = DecodeLimits::default();
    if max_rows.fract() != 0.0 || !(0.0..=limits.max_collection_items as f64).contains(&max_rows) {
        return Err(JsValue::from_str("invalid page row limit"));
    }
    if bytes.length() as usize > limits.max_frame_bytes {
        return Err(JsValue::from_str("page exceeds byte limit"));
    }
    if schema
        .fields()
        .iter()
        .any(|f| f.field_type().is_collection())
    {
        return Err(JsValue::from_str(
            "page decoder requires a scalar projection",
        ));
    }
    let prototype = Object::get_prototype_of(&Object::new());
    let keys = schema
        .fields()
        .iter()
        .map(|field| {
            let key: JsString = field.name().into();
            let inherited = Reflect::has_str(&prototype, &key)?;
            Ok((key, inherited))
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    let descriptor = PropertyDescriptor::new();
    descriptor.set_enumerable(true);
    descriptor.set_writable(true);
    descriptor.set_configurable(true);
    let rows = Array::new();
    let input = bytes.to_vec();
    let error = |err: fury_core::error::FuryError| JsValue::from_str(&err.to_string());
    let mut page = PageReader::new(&input, schema, max_rows as usize, &limits).map_err(error)?;
    while let Some(mut reader) = page.next_frame().map_err(error)? {
        let row = Object::new();
        while let Some(field) = reader.next_scalar(schema).map_err(error)? {
            if let ScalarField::Known { index, value } = field {
                let value = match value {
                    ProjectedValue::Text(text) => JsValue::from_str(text),
                    ProjectedValue::Bytes(bytes) => Uint8Array::from(bytes).into(),
                    ProjectedValue::Owned(value) => scalar_value(value, exact)?,
                };
                let (key, inherited) = &keys[index];
                set_field(&row, key, *inherited, &value, &descriptor)?;
            }
        }
        rows.push(&row);
    }
    Ok(rows)
}

fn set_field(
    row: &Object,
    key: &JsString,
    inherited: bool,
    value: &JsValue,
    descriptor: &PropertyDescriptor,
) -> Result<(), JsValue> {
    // Write an own property for an inherited name, bypassing inherited setters.
    if inherited {
        descriptor.set_value(value);
        Object::define_property_str(row, key, descriptor)?;
    } else if !Reflect::set_str(row, key, value)? {
        return Err(JsValue::from_str("could not set page field"));
    }
    Ok(())
}

fn signed_integer(n: i64, exact: bool) -> JsValue {
    if !exact && n.unsigned_abs() <= MAX_SAFE_INTEGER as u64 {
        (n as f64).into()
    } else {
        BigInt::from(n).into()
    }
}

fn scalar_value(value: ValueType, exact: bool) -> Result<JsValue, JsValue> {
    Ok(match value {
        ValueType::None => JsValue::NULL,
        ValueType::Int8(v) => v.into(),
        ValueType::Int16(v) => v.into(),
        ValueType::Int32(v) => v.into(),
        ValueType::Int64(v) => signed_integer(v, exact),
        ValueType::UInt8(v) => v.into(),
        ValueType::UInt16(v) => v.into(),
        ValueType::UInt32(v) => v.into(),
        ValueType::UInt64(v) if !exact && v <= MAX_SAFE_INTEGER as u64 => (v as f64).into(),
        ValueType::UInt64(v) => BigInt::from(v).into(),
        ValueType::Float32(v) => v.into(),
        ValueType::Float64(v) => v.into(),
        ValueType::Bool(v) => v.into(),
        ValueType::String(s) => s.into(),
        ValueType::Bytes(b) => Uint8Array::from(b.as_slice()).into(),
        ValueType::Uuid(u) => u.to_string().into(),
        ValueType::DateTime(d) => Date::new(&(d.and_utc().timestamp_millis() as f64).into()).into(),
        ValueType::Date(d) => Date::new(
            &(d.and_time(chrono::NaiveTime::MIN)
                .and_utc()
                .timestamp_millis() as f64)
                .into(),
        )
        .into(),
        _ => {
            return Err(JsValue::from_str(
                "page decoder requires a scalar projection",
            ));
        }
    })
}
