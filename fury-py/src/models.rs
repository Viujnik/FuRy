use crate::errors::fury_error_to_pyerr;
use crate::runtime_registry;
use fury_core::encoder::{
    DecodeLimits, buffer::BinaryRecord, limits::ValueBudget, value::ValueType,
};
use fury_core::schema::registry::{FieldSchema, ModelSchema, get_global_registry};
use pyo3::types::{PyAny, PyBytes, PyDict, PyType};
use pyo3::{
    exceptions::{PyAttributeError, PyValueError},
    prelude::*,
};
use std::sync::Arc;
mod input;
mod types;

use input::{record_from_fields, to_value};
pub(crate) use types::parse_python_type;
use types::value_to_python;

const DESCRIPTOR: &str = "__fury_model_descriptor__";

#[pyclass(frozen)]
struct ModelDescriptor {
    schema: Arc<ModelSchema>,
    defaults: Vec<Option<Arc<ValueType>>>,
}

#[pyclass]
struct DecodedRecord(Option<BinaryRecord>);

#[pyclass(frozen)]
struct ModelField {
    name: String,
    default: Option<Arc<ValueType>>,
}

#[pymethods]
impl ModelField {
    fn __get__(
        slf: &Bound<'_, Self>,
        model: Option<PyRef<'_, BaseModel>>,
        _owner: &Bound<'_, PyType>,
    ) -> PyResult<Py<PyAny>> {
        let property = slf.get();
        let Some(model) = model else {
            return match &property.default {
                Some(default) => value_to_python(slf.py(), default),
                None => Ok(slf.clone().into_any().unbind()),
            };
        };
        let name = &property.name;
        if let Some(value) = model.record.get_field_value(name) {
            return value_to_python(slf.py(), &value);
        }
        if model
            .record
            .schema()
            .find_field(name)
            .is_some_and(FieldSchema::is_nullable)
        {
            return Ok(slf.py().None());
        }
        Err(PyAttributeError::new_err(format!(
            "Field '{name}' not found"
        )))
    }

    fn __set__(
        &self,
        mut model: PyRefMut<'_, BaseModel>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        model.update_field(&self.name, value)
    }
}

fn field_default(
    cls: &Bound<'_, PyType>,
    field: &FieldSchema,
    slot_descriptor_type: &Bound<'_, PyType>,
    budget: &mut ValueBudget,
) -> PyResult<Option<Arc<ValueType>>> {
    let value = match cls.getattr(field.name()) {
        Ok(value) => value,
        Err(error) if error.is_instance_of::<PyAttributeError>(cls.py()) => return Ok(None),
        Err(error) => return Err(error),
    };
    // Python installs a storage descriptor for each named slot. It supplies no value.
    if value.get_type().is(slot_descriptor_type) {
        return Ok(None);
    }
    let default = if let Ok(inherited) = value.cast::<ModelField>() {
        inherited.get().default.clone()
    } else {
        Some(Arc::new(to_value(&value, field.field_type(), budget, 0)?))
    };
    if default.as_deref().is_some_and(|value| {
        (!field.is_nullable() && value.is_none()) || !value.matches_type(field.field_type(), 0)
    }) {
        return Err(PyValueError::new_err(format!(
            "Invalid default for field '{}'",
            field.name()
        )));
    }
    Ok(default)
}

fn model_descriptor<'py>(model: &Bound<'py, PyAny>) -> PyResult<Bound<'py, ModelDescriptor>> {
    Ok(model
        .cast::<PyType>()?
        .getattr("__dict__")?
        .get_item(DESCRIPTOR)
        .map_err(|err| {
            if err.is_instance_of::<pyo3::exceptions::PyKeyError>(model.py()) {
                PyValueError::new_err("expected a registered FuRy model class")
            } else {
                err
            }
        })?
        .cast_into::<ModelDescriptor>()?)
}

pub(crate) fn model_schema(model: &Bound<'_, PyAny>) -> PyResult<Arc<ModelSchema>> {
    Ok(Arc::clone(&model_descriptor(model)?.get().schema))
}

fn schema_id(class: &Bound<'_, PyType>, name: String) -> PyResult<String> {
    let value = class
        .getattr("__dict__")?
        .call_method1("get", ("__fury_schema_id__",))?;
    if value.is_none() {
        return Ok(name);
    }
    let id = value.extract::<String>()?;
    let valid_segment = |segment: &str| {
        let mut bytes = segment.bytes();
        bytes
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    if !id.contains('.') || !id.split('.').all(valid_segment) {
        return Err(PyValueError::new_err(
            "use a dotted schema ID such as billing.v1.Order",
        ));
    }
    Ok(id)
}

/// A Python model backed by a finished FuRy record.
/// Each field read materializes just that field as a Python value.
#[pyclass(subclass, skip_from_py_object)]
pub struct BaseModel {
    record: BinaryRecord,
}

#[pymethods]
impl BaseModel {
    /// Encode keyword fields, applying declared defaults and checking required fields.
    #[new]
    #[classmethod]
    #[pyo3(signature = (_decoded=None, /, **fields))]
    fn new(
        cls: &Bound<'_, PyType>,
        _decoded: Option<PyRefMut<'_, DecodedRecord>>,
        fields: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        // from_bytes and database reads already own a validated, indexed record.
        if let Some(mut decoded) = _decoded {
            let record = decoded
                .0
                .take()
                .ok_or_else(|| PyValueError::new_err("Record already consumed"))?;
            return Ok(Self { record });
        }
        let descriptor = model_descriptor(cls.as_any())?;
        let descriptor = descriptor.get();
        let record =
            record_from_fields(Arc::clone(&descriptor.schema), &descriptor.defaults, fields)?;
        Ok(Self { record })
    }

    /// Registers the model schema when a subclass is defined.
    ///
    /// This is called automatically by Python when a class inherits from BaseModel.
    /// It extracts type annotations and registers the schema in the global registry.
    #[classmethod]
    #[pyo3(signature = (**_kwargs))]
    fn __init_subclass__<'py>(
        _cls: &Bound<'py, PyType>,
        _kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<()> {
        let name: String = _cls.getattr("__name__")?.extract()?;

        let mro_result: PyResult<Vec<Bound<'py, PyType>>> = _cls
            .mro()
            .iter()
            .map(|x| x.cast_into::<PyType>().map_err(|e| e.into()))
            .collect();

        let mro: Vec<Bound<'py, PyType>> = mro_result?;

        let mut ordered: Vec<(String, Bound<'py, PyAny>)> = Vec::new();
        for base_class in mro.iter().rev() {
            if let Ok(annotations_obj) = base_class.getattr("__annotations__")
                && let Ok(dict) = annotations_obj.cast::<PyDict>()
            {
                // Resolve postponed annotations only when the class supplies them.
                let hints = if dict
                    .values()
                    .iter()
                    .any(|value| value.is_instance_of::<pyo3::types::PyString>())
                {
                    let options = PyDict::new(base_class.py());
                    options.set_item("include_extras", true)?;
                    Some(base_class.py().import("typing")?.call_method(
                        "get_type_hints",
                        (base_class,),
                        Some(&options),
                    )?)
                } else {
                    None
                };
                for (key, annotation) in dict.iter() {
                    let k: String = key.extract()?;
                    let value = match &hints {
                        Some(hints) => hints.get_item(&key)?,
                        None => annotation,
                    };
                    match ordered.iter_mut().find(|(name, _)| *name == k) {
                        Some(slot) => slot.1 = value,
                        None => ordered.push((k, value)),
                    }
                }
            }
        }
        let base = _cls.py().get_type::<BaseModel>();
        let slot_descriptor_type = _cls
            .py()
            .import("types")?
            .getattr("MemberDescriptorType")?
            .cast_into::<PyType>()?;
        let mut fields = Vec::with_capacity(ordered.len());
        let mut defaults = Vec::with_capacity(ordered.len());
        let mut budget = ValueBudget::default();
        for (field_name, py_type) in ordered {
            if field_name.starts_with("__") || base.hasattr(field_name.as_str())? {
                return Err(PyValueError::new_err(format!(
                    "Reserved FuRy field '{field_name}'"
                )));
            }
            let (field_type, is_nullable) = parse_python_type(&py_type)?;
            let field = FieldSchema::new(field_name, field_type, is_nullable);
            defaults.push(field_default(
                _cls,
                &field,
                &slot_descriptor_type,
                &mut budget,
            )?);
            fields.push(field);
        }

        let id = schema_id(_cls, name)?;
        let schema = Arc::new(ModelSchema::new(id.clone(), fields));
        let emit = std::env::var_os("FURY_EMIT_MODELS").is_some();
        let stable = id.contains('.');
        if !emit {
            runtime_registry().register_in_memory((*schema).clone(), stable)
        } else if stable {
            get_global_registry().register_stable_with_cache((*schema).clone(), true)
        } else {
            get_global_registry().register_with_cache((*schema).clone(), true)
        }
        .map_err(fury_error_to_pyerr)?;
        for (field, default) in schema.fields().iter().zip(&defaults) {
            let property = ModelField {
                name: field.name().to_owned(),
                default: default.clone(),
            };
            _cls.setattr(field.name(), Py::new(_cls.py(), property)?)?;
        }
        _cls.setattr(
            DESCRIPTOR,
            Py::new(_cls.py(), ModelDescriptor { schema, defaults })?,
        )?;

        if emit {
            println!("__FURY_MODEL__:{id}");
        }

        Ok(())
    }

    /// Returns the raw binary buffer as Python bytes.
    fn to_bytes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
        let bytes = self.record.as_bytes().map_err(fury_error_to_pyerr)?;
        Ok(PyBytes::new(py, bytes))
    }

    /// Read one complete v2/v3 frame. The returned model owns its Rust record.
    #[classmethod]
    fn from_bytes(cls: &Bound<'_, PyType>, data: &Bound<'_, PyBytes>) -> PyResult<Py<PyAny>> {
        let limits = DecodeLimits::default();
        let bytes = data.as_bytes();
        if bytes.len() > limits.max_frame_bytes {
            return Err(PyValueError::new_err("FuRy record exceeds the byte limit"));
        }
        let schema = model_schema(cls.as_any())?;
        let record = BinaryRecord::from_raw_bytes_with_limits(bytes.to_vec(), &schema, limits)
            .map_err(fury_error_to_pyerr)?;
        for field in schema.fields() {
            if !field.is_nullable() && record.get_field_offset(field.name()).is_none() {
                return Err(PyValueError::new_err(format!(
                    "Missing field '{}'",
                    field.name()
                )));
            }
        }
        create_py_model_instance(cls.as_any(), record)
    }

    /// Change one field using the core editor. Other fields keep their encoded bytes.
    fn update_field(&mut self, name: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let record = &mut self.record;
        let field = record
            .schema()
            .find_field(name)
            .ok_or_else(|| PyAttributeError::new_err(format!("Field '{name}' not found")))?;
        let value = to_value(value, field.field_type(), &mut ValueBudget::default(), 0)?;
        record
            .update_field(name, value)
            .map_err(fury_error_to_pyerr)?;
        record.finish().map_err(fury_error_to_pyerr)?;
        Ok(())
    }
}

impl std::fmt::Debug for BaseModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BaseModel")
            .field("schema_name", &self.record.schema().name())
            .field("buffer_len", &self.record.len())
            .finish()
    }
}

/// Move a Rust record and its existing lookup index to a Python model.
pub fn create_py_model_instance(
    model_class: &Bound<'_, PyAny>,
    record: BinaryRecord,
) -> PyResult<Py<PyAny>> {
    let py = model_class.py();
    let decoded = Py::new(py, DecodedRecord(Some(record)))?;
    let instance = py
        .get_type::<BaseModel>()
        .call_method1("__new__", (model_class, decoded))?;

    Ok(instance.unbind())
}
