use super::WasmRecord;
use fury_core::encoder::value::ValueType;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
impl WasmRecord {
    /// Deserializes a list of nested objects, instantiating them via the provided JS constructor.
    #[wasm_bindgen(js_name = getObjectList)]
    pub fn get_object_list(
        &self,
        field_name: &str,
        constructor: js_sys::Function,
    ) -> Result<js_sys::Array, JsValue> {
        let items = match self.decode(field_name)? {
            ValueType::List(i) => i,
            ValueType::None => return Ok(js_sys::Array::new()),
            other => {
                return Err(JsValue::from_str(&format!(
                    "'{field_name}' is {other:?}, not a list"
                )));
            }
        };
        let out = js_sys::Array::new();
        for item in items {
            let child: Vec<u8> = match item {
                ValueType::Object(b) | ValueType::Bytes(b) => b,
                other => return Err(JsValue::from_str(&format!("list item is {other:?}"))),
            };
            let copy = js_sys::Uint8Array::from(child.as_slice());
            let args = js_sys::Array::new();
            args.push(&copy.into());
            out.push(&js_sys::Reflect::construct(&constructor, &args)?);
        }
        Ok(out)
    }

    /// Serializes an array of JavaScript model instances back into a raw byte layout.
    #[wasm_bindgen(js_name = setObjectList)]
    pub fn set_object_list(
        &mut self,
        field_name: &str,
        value: js_sys::Array,
    ) -> Result<(), JsValue> {
        let limits = fury_core::encoder::limits::DecodeLimits::default();
        let count = value.length();
        if count as usize >= limits.max_total_values || count as usize > limits.max_collection_items
        {
            return Err(JsValue::from_str(
                "object list exceeds the collection limit",
            ));
        }
        let mut remaining = limits.max_frame_bytes;
        let mut items = Vec::with_capacity(count as usize);
        for i in 0..count {
            let inst = value.get(i);
            let f = js_sys::Reflect::get(&inst, &"toBytes".into())?
                .dyn_into::<js_sys::Function>()
                .map_err(|_| JsValue::from_str("list items must expose toBytes()"))?;
            let bytes = js_sys::Reflect::apply(&f, &inst, &js_sys::Array::new())?
                .dyn_into::<js_sys::Uint8Array>()
                .map_err(|_| JsValue::from_str("toBytes() must return Uint8Array"))?;
            remaining = remaining
                .checked_sub(5)
                .and_then(|bytes_left| bytes_left.checked_sub(bytes.length() as usize))
                .ok_or_else(|| JsValue::from_str("object list exceeds the frame limit"))?;
            items.push(ValueType::Object(bytes.to_vec()));
        }
        self.set_field(field_name, ValueType::List(items))
    }
}
