use crate::get_global_registry;
use fury_core::encoder::buffer::BinaryRecord;
use fury_core::encoder::value::ValueType;
use fury_core::schema::field::FieldType;
use fury_core::schema::registry::{FieldSchema, ModelSchema};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

mod numbers;
mod objects;

pub(crate) const MAX_SAFE_INTEGER: i64 = (1_i64 << 53) - 1;

/// Represents a binary record mapped to a specific schema in WebAssembly.
///
/// Provides zero-copy or minimal-allocation access to binary data,
/// acting as a thin, high-performance wrapper around `fury_core::BinaryRecord`.
#[wasm_bindgen]
pub struct WasmRecord {
    inner: BinaryRecord,
}

struct CachedSchema {
    name: js_sys::JsString,
    schema: Arc<ModelSchema>,
    revision: usize,
}

thread_local! {
    static LAST_SCHEMA: std::cell::RefCell<Option<CachedSchema>> = const { std::cell::RefCell::new(None) };
}

fn resolve_model(name: &js_sys::JsString) -> Result<Arc<ModelSchema>, JsValue> {
    let registry = get_global_registry();
    let revision = registry.revision();
    let cached = LAST_SCHEMA.with_borrow(|last| {
        let last = last.as_ref()?;
        (Some(last.revision) == revision && last.name == *name).then(|| Arc::clone(&last.schema))
    });
    if let Some(schema) = cached {
        return Ok(schema);
    }
    if !name.is_string() || name.length() > u8::MAX.into() {
        return Err(JsValue::from_str(
            "expected a model name within the schema limit",
        ));
    }
    let key = String::from(name);
    let schema = registry.get(&key).ok_or_else(|| {
        JsValue::from_str(&format!(
            "Schema '{key}' absent from registry — call loadRegistry() first"
        ))
    })?;
    if let Some(revision) = revision {
        LAST_SCHEMA.set(Some(CachedSchema {
            name: name.clone(),
            schema: Arc::clone(&schema),
            revision,
        }));
    }
    Ok(schema)
}

impl WasmRecord {
    /// Construct from bytes already owned by Rust.
    pub fn new(schema_name: &str, buffer: Option<Vec<u8>>) -> Result<Self, JsValue> {
        let schema = get_global_registry().get(schema_name).ok_or_else(|| {
            JsValue::from_str(&format!(
                "Schema '{schema_name}' absent from registry — call loadRegistry() first"
            ))
        })?;
        Self::from_buffer(schema, buffer)
    }

    /// Set a string from a borrowed Rust value.
    pub fn set_string(&mut self, field_name: &str, value: &str) -> Result<(), JsValue> {
        self.set_string_js(field_name, value.to_owned())
    }

    pub(crate) fn with_schema(
        schema: Arc<ModelSchema>,
        buffer: Option<&js_sys::Uint8Array>,
    ) -> Result<Self, JsValue> {
        if buffer.is_some_and(|data| {
            data.length() as usize > fury_core::encoder::DecodeLimits::default().max_frame_bytes
        }) {
            return Err(JsValue::from_str("record exceeds byte limit"));
        }
        Self::from_buffer(schema, buffer.map(js_sys::Uint8Array::to_vec))
    }

    fn from_buffer(schema: Arc<ModelSchema>, buffer: Option<Vec<u8>>) -> Result<Self, JsValue> {
        let inner = match buffer {
            Some(data) => BinaryRecord::from_raw_bytes(data, &schema)
                .map_err(|e| JsValue::from_str(&e.to_string()))?,
            None => BinaryRecord::new(schema),
        };
        Ok(Self { inner })
    }
}

#[wasm_bindgen]
impl WasmRecord {
    /// Creates a new `WasmRecord` from an optional binary buffer.
    ///
    /// # Arguments
    /// * `schema_name` - The name of the schema to validate against.
    /// * `buffer` - Optional raw byte array. If `None`, an empty record is created.
    ///
    /// # Errors
    /// Returns a `JsValue` error if the schema is not found in the global registry
    /// or if the binary data fails to parse.
    #[wasm_bindgen(constructor)]
    pub fn from_js(
        schema_name: &js_sys::JsString,
        #[wasm_bindgen(unchecked_optional_param_type = "Uint8Array | null")]
        buffer: &js_sys::Uint8Array,
    ) -> Result<WasmRecord, JsValue> {
        let schema = resolve_model(schema_name)?;
        Self::with_schema(schema, (!buffer.is_null_or_undefined()).then_some(buffer))
    }

    #[inline]
    fn field_schema(&self, field_name: &str) -> Result<&FieldSchema, JsValue> {
        self.inner
            .schema()
            .find_field(field_name)
            .ok_or_else(|| JsValue::from_str(&format!("Field '{field_name}' not in schema")))
    }

    #[inline]
    fn decode(&self, field_name: &str) -> Result<ValueType, JsValue> {
        if let Some(value) = self.inner.get_field_value(field_name) {
            return Ok(value);
        }
        self.field_schema(field_name)?;
        Err(JsValue::from_str(&format!(
            "Field '{field_name}' was never set"
        )))
    }

    /// Writes an explicit null to a nullable field.
    #[wasm_bindgen(js_name = setNull)]
    pub fn set_null(&mut self, field_name: &str) -> Result<(), JsValue> {
        self.set_field(field_name, ValueType::None)
    }

    /// Extracts a UTF-8 string from the binary payload.
    /// Note: Allocation is required here as JS strings are UTF-16.
    #[wasm_bindgen(js_name = getString)]
    pub fn get_string(&self, field_name: &str) -> Result<JsValue, JsValue> {
        match self.decode(field_name)? {
            ValueType::None => Ok(JsValue::NULL),
            ValueType::String(s) => Ok(s.into()),
            other => Err(JsValue::from_str(&format!(
                "Field '{field_name}' holds {other:?}, not a string"
            ))),
        }
    }

    /// Moves the string received from JavaScript into the record setter.
    #[wasm_bindgen(js_name = setString)]
    pub fn set_string_js(&mut self, field_name: &str, value: String) -> Result<(), JsValue> {
        self.set_field(field_name, ValueType::String(value))
    }

    /// Reads a canonical lowercase UUID string or an explicit null.
    ///
    /// Returns an error if the field is missing or holds a different value type.
    #[wasm_bindgen(js_name = getUuid, unchecked_return_type = "string | null")]
    pub fn get_uuid(&self, field_name: &str) -> Result<JsValue, JsValue> {
        match self.decode(field_name)? {
            ValueType::None => Ok(JsValue::NULL),
            ValueType::Uuid(value) => Ok(JsValue::from_str(
                value.hyphenated().encode_lower(&mut [0; 36]),
            )),
            _ => Err(JsValue::from_str(&format!(
                "Field '{field_name}' does not hold a UUID"
            ))),
        }
    }

    /// Parses and stores a UUID without changing the field if parsing fails.
    ///
    /// Returns an error for invalid UUID text or an incompatible field.
    #[wasm_bindgen(js_name = setUuid)]
    pub fn set_uuid(&mut self, field_name: &str, value: &str) -> Result<(), JsValue> {
        let value = value
            .parse()
            .map_err(|_| JsValue::from_str(&format!("Invalid UUID for field '{field_name}'")))?;
        self.set_field(field_name, ValueType::Uuid(value))
    }

    /// Reads a single byte to evaluate a native boolean value.
    #[wasm_bindgen(js_name = getBool)]
    pub fn get_bool(&self, field_name: &str) -> Result<JsValue, JsValue> {
        match self.decode(field_name)? {
            ValueType::None => Ok(JsValue::NULL),
            ValueType::Bool(b) => Ok(b.into()),
            other => Err(JsValue::from_str(&format!(
                "Field '{field_name}' holds {other:?}, not a bool"
            ))),
        }
    }

    /// Encodes a boolean flag directly into the binary stream.
    #[wasm_bindgen(js_name = setBool)]
    pub fn set_bool(&mut self, field_name: &str, value: bool) -> Result<(), JsValue> {
        self.set_field(field_name, ValueType::Bool(value))
    }

    /// Instantiates a native JavaScript `Date` object from a serialized ISO string.
    #[wasm_bindgen(js_name = getDate)]
    pub fn get_date(&self, field_name: &str) -> Result<JsValue, JsValue> {
        match self.decode(field_name)? {
            ValueType::None => Ok(JsValue::NULL),
            ValueType::DateTime(dt) => Ok(js_sys::Date::new(&JsValue::from_f64(
                dt.and_utc().timestamp_millis() as f64,
            ))
            .into()),
            ValueType::Date(d) => Ok(js_sys::Date::new(&JsValue::from_f64(
                d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis() as f64,
            ))
            .into()),
            other => Err(JsValue::from_str(&format!(
                "'{field_name}' holds {other:?}, not a date"
            ))),
        }
    }

    /// Converts a JavaScript `Date` instance into an ISO string for binary storage.
    #[wasm_bindgen(js_name = setDate)]
    pub fn set_date(&mut self, field_name: &str, value: &js_sys::Date) -> Result<(), JsValue> {
        let ms = value.get_time();
        if ms.is_nan() {
            return Err(JsValue::from_str("Invalid Date"));
        }
        let field = self.field_schema(field_name)?;
        let typed = match field.field_type() {
            FieldType::DateTime => {
                let dt = chrono::DateTime::from_timestamp_millis(ms as i64)
                    .ok_or_else(|| JsValue::from_str("Date out of range"))?
                    .naive_utc();
                ValueType::DateTime(dt)
            }
            FieldType::Date => {
                let days = (ms as i64).div_euclid(86_400_000) as i32;
                let date = chrono::NaiveDate::from_ymd_opt(1970, 1, 1)
                    .and_then(|e| e.checked_add_signed(chrono::Duration::days(days as i64)))
                    .ok_or_else(|| JsValue::from_str("Date out of range"))?;
                ValueType::Date(date)
            }
            other => {
                return Err(JsValue::from_str(&format!(
                    "Cannot write date into {other:?}"
                )));
            }
        };
        self.set_field(field_name, typed)
    }

    #[wasm_bindgen(js_name = getBytes)]
    pub fn get_bytes(&self, field_name: &str) -> Result<JsValue, JsValue> {
        match self.decode(field_name)? {
            ValueType::None => Ok(JsValue::NULL),
            ValueType::Bytes(b) => Ok(js_sys::Uint8Array::from(b.as_slice()).into()),
            other => Err(JsValue::from_str(&format!(
                "Field '{field_name}' holds {other:?}, not bytes"
            ))),
        }
    }

    #[wasm_bindgen(js_name = setBytes)]
    pub fn set_bytes(
        &mut self,
        field_name: &str,
        value: &js_sys::Uint8Array,
    ) -> Result<(), JsValue> {
        if value.length() as usize > fury_core::encoder::DecodeLimits::default().max_frame_bytes {
            return Err(JsValue::from_str("bytes exceed frame limit"));
        }
        self.set_field(field_name, ValueType::Bytes(value.to_vec()))
    }

    /// Finalizes the record; must be called before toBytes() after any setters.
    #[wasm_bindgen(js_name = finish)]
    pub fn finish(&mut self) -> Result<(), JsValue> {
        self.inner
            .finish()
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(())
    }

    /// Exports the mutated binary record as a native JavaScript `Uint8Array`.
    #[wasm_bindgen(js_name = toBytes)]
    pub fn to_bytes(&self) -> Result<js_sys::Uint8Array, JsValue> {
        self.inner
            .as_bytes()
            .map_err(|e| JsValue::from_str(&e.to_string()))
            .map(js_sys::Uint8Array::from)
    }

    /// Exports the record from either writeable or finished state.
    #[wasm_bindgen(js_name = toFinishedBytes)]
    pub fn to_finished_bytes(&mut self) -> Result<js_sys::Uint8Array, JsValue> {
        if !self.inner.is_finished() {
            self.finish()?;
        }
        self.to_bytes()
    }

    #[inline]
    fn set_field(&mut self, field_name: &str, value: ValueType) -> Result<(), JsValue> {
        self.inner
            .update_field(field_name, value)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}
