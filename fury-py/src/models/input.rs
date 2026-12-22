use crate::{conversion::python_to_temporal_value, errors::fury_error_to_pyerr};
use fury_core::{
    encoder::{buffer::BinaryRecord, limits::ValueBudget, value::ValueType},
    schema::registry::{FieldType, ModelSchema},
};
use pyo3::{
    exceptions::{PyTypeError, PyValueError},
    prelude::*,
    types::{PyBool, PyByteArray, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString},
};
use std::sync::Arc;

pub(super) fn record_from_fields(
    schema: Arc<ModelSchema>,
    defaults: &[Option<Arc<ValueType>>],
    fields: Option<&Bound<'_, PyDict>>,
) -> PyResult<BinaryRecord> {
    if let Some(fields) = fields {
        for (key, _) in fields.iter() {
            let name = key.cast::<PyString>()?.to_str()?;
            if schema.find_field(name).is_none() {
                return Err(PyValueError::new_err(format!("Unknown field '{name}'")));
            }
        }
    }
    let mut record = BinaryRecord::new(Arc::clone(&schema));
    let mut budget = ValueBudget::default();
    for (field, default) in schema.fields().iter().zip(defaults) {
        let name = field.name();
        let supplied = fields
            .map(|values| values.get_item(name))
            .transpose()?
            .flatten();
        let value = match supplied {
            Some(value) => to_value(&value, field.field_type(), &mut budget, 0)?,
            None if default.is_some() => default.as_deref().unwrap().clone(),
            None if field.is_nullable() => {
                budget
                    .enter(field.field_type(), true, 0)
                    .map_err(fury_error_to_pyerr)?;
                ValueType::None
            }
            None => return Err(PyValueError::new_err(format!("Missing field '{name}'"))),
        };
        record.set_field(name, value).map_err(fury_error_to_pyerr)?;
    }
    record.finish().map_err(fury_error_to_pyerr)?;
    Ok(record)
}

pub(super) fn to_value(
    obj: &Bound<'_, PyAny>,
    ty: &FieldType,
    budget: &mut ValueBudget,
    depth: usize,
) -> PyResult<ValueType> {
    budget
        .enter(ty, obj.is_none(), depth)
        .map_err(fury_error_to_pyerr)?;
    if obj.is_none() {
        return Ok(ValueType::None);
    }
    let wrong_type = || PyTypeError::new_err(format!("Expected {ty}"));
    Ok(match ty {
        FieldType::Int8
        | FieldType::Int16
        | FieldType::Int32
        | FieldType::Int64
        | FieldType::UInt8
        | FieldType::UInt16
        | FieldType::UInt32
        | FieldType::UInt64 => {
            let value = obj.cast::<PyInt>()?;
            if value.is_instance_of::<PyBool>() {
                return Err(wrong_type());
            }
            match ty {
                FieldType::Int8 => ValueType::Int8(value.extract()?),
                FieldType::Int16 => ValueType::Int16(value.extract()?),
                FieldType::Int32 => ValueType::Int32(value.extract()?),
                FieldType::Int64 => ValueType::Int64(value.extract()?),
                FieldType::UInt8 => ValueType::UInt8(value.extract()?),
                FieldType::UInt16 => ValueType::UInt16(value.extract()?),
                FieldType::UInt32 => ValueType::UInt32(value.extract()?),
                FieldType::UInt64 => ValueType::UInt64(value.extract()?),
                _ => unreachable!("matched integer type"),
            }
        }
        FieldType::Bool => ValueType::Bool(obj.cast::<PyBool>()?.extract()?),
        FieldType::Float32 => ValueType::Float32(obj.cast::<PyFloat>()?.extract()?),
        FieldType::Float64 => ValueType::Float64(obj.cast::<PyFloat>()?.extract()?),
        FieldType::String => {
            let text = obj.cast::<PyString>()?.to_str()?;
            budget
                .claim_bytes(text.len())
                .map_err(fury_error_to_pyerr)?;
            ValueType::String(text.to_owned())
        }
        FieldType::Bytes => {
            if let Ok(bytes) = obj.cast::<PyBytes>() {
                let bytes = bytes.as_bytes();
                budget
                    .claim_bytes(bytes.len())
                    .map_err(fury_error_to_pyerr)?;
                ValueType::Bytes(bytes.to_vec())
            } else {
                let bytes = obj.cast::<PyByteArray>()?;
                budget
                    .claim_bytes(bytes.len())
                    .map_err(fury_error_to_pyerr)?;
                ValueType::Bytes(bytes.to_vec())
            }
        }
        FieldType::List(inner) => {
            let list = obj.cast::<PyList>()?;
            budget
                .check_children(list.len(), 1)
                .map_err(fury_error_to_pyerr)?;
            ValueType::List(
                list.iter()
                    .map(|item| to_value(&item, inner, budget, depth + 1))
                    .collect::<PyResult<_>>()?,
            )
        }
        FieldType::Map(key_type, value_type) => {
            let dict = obj.cast::<PyDict>()?;
            budget
                .check_children(dict.len(), 2)
                .map_err(fury_error_to_pyerr)?;
            let mut values = Vec::with_capacity(dict.len());
            for (key, value) in dict.iter() {
                values.push((
                    to_value(&key, key_type, budget, depth + 1)?,
                    to_value(&value, value_type, budget, depth + 1)?,
                ));
            }
            ValueType::Map(values)
        }
        FieldType::Date | FieldType::DateTime | FieldType::Uuid => python_to_temporal_value(obj)?
            .filter(|value| value.matches_type(ty, depth))
            .ok_or_else(wrong_type)?,
        _ => return Err(wrong_type()),
    })
}
