#[cfg(feature = "postgres")]
use crate::errors::fury_error_to_pyerr;
use fury_core::encoder::value::ValueType;
#[cfg(feature = "postgres")]
use fury_postgres::SqlValue;
use pyo3::prelude::*;
#[cfg(feature = "postgres")]
use pyo3::types::{PyBool, PyBytes, PyFloat, PyInt, PyString};

/// Converts a Python object to a SQL-compatible `SqlValue`.
///
/// Supports the following Python types:
/// - `None` → `SqlValue::Null`
/// - `SqlNull(type)` → `SqlValue::TypedNull`
/// - `str` → `SqlValue::String`
/// - `int` → `SqlValue::Int64`
/// - `bool` → `SqlValue::Bool`
/// - `float` → `SqlValue::Float64`
/// - `bytes` → `SqlValue::Bytes`
/// - `uuid.UUID` → `SqlValue::Uuid`
/// - `date` or timezone-naive `datetime` → the matching PostgreSQL temporal type
///
/// # Errors
///
/// Returns `TypeError` if the Python type is not supported.
#[cfg(feature = "postgres")]
pub fn python_to_sql_value(obj: &Bound<'_, PyAny>) -> PyResult<SqlValue> {
    if obj.is_none() {
        return Ok(SqlValue::Null);
    }
    if let Ok(value) = obj.cast::<crate::db::SqlNull>() {
        return Ok(SqlValue::TypedNull(value.get().0.clone()));
    }

    // bool MUST be checked before int (bool is a subclass of int in Python)
    if let Ok(py_bool) = obj.cast::<PyBool>() {
        return Ok(SqlValue::Bool(py_bool.extract()?));
    }

    if let Ok(py_str) = obj.cast::<PyString>() {
        let s: String = py_str.extract()?;
        return Ok(SqlValue::String(s));
    }

    if let Ok(py_int) = obj.cast::<PyInt>() {
        let val: i64 = py_int.extract()?;
        return Ok(SqlValue::Int64(val));
    }

    if let Ok(py_float) = obj.cast::<PyFloat>() {
        let val: f64 = py_float.extract()?;
        return Ok(SqlValue::Float64(val));
    }

    if let Ok(py_bytes) = obj.cast::<PyBytes>() {
        let val: Vec<u8> = py_bytes.extract()?;
        return Ok(SqlValue::Bytes(val));
    }

    if let Some(value) = python_to_temporal_value(obj)? {
        return SqlValue::try_from(value).map_err(fury_error_to_pyerr);
    }
    let type_name = obj.get_type().name()?;
    Err(pyo3::exceptions::PyTypeError::new_err(format!(
        "Unsupported Python type for SQL argument '{type_name}'"
    )))
}

pub(crate) fn python_to_temporal_value(obj: &Bound<'_, PyAny>) -> PyResult<Option<ValueType>> {
    let type_name: String = obj.get_type().name()?.extract()?;
    let module: String = obj
        .get_type()
        .getattr("__module__")?
        .extract()
        .unwrap_or_default();

    match (module.as_str(), type_name.as_str()) {
        ("datetime", "datetime") => {
            if !obj.call_method0("utcoffset")?.is_none() {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "datetime values must be timezone-naive",
                ));
            }
            let year: i32 = obj.getattr("year")?.extract()?;
            let month: u32 = obj.getattr("month")?.extract()?;
            let day: u32 = obj.getattr("day")?.extract()?;
            let hour: u32 = obj.getattr("hour")?.extract()?;
            let minute: u32 = obj.getattr("minute")?.extract()?;
            let second: u32 = obj.getattr("second")?.extract()?;
            let microsecond: u32 = obj.getattr("microsecond")?.extract()?;
            let dt = chrono::NaiveDate::from_ymd_opt(year, month, day)
                .and_then(|d| d.and_hms_micro_opt(hour, minute, second, microsecond))
                .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("Invalid datetime"))?;
            Ok(Some(ValueType::DateTime(dt)))
        }
        ("datetime", "date") => {
            let year: i32 = obj.getattr("year")?.extract()?;
            let month: u32 = obj.getattr("month")?.extract()?;
            let day: u32 = obj.getattr("day")?.extract()?;
            let d = chrono::NaiveDate::from_ymd_opt(year, month, day)
                .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("Invalid date"))?;
            Ok(Some(ValueType::Date(d)))
        }
        ("uuid", "UUID") => {
            let uuid_str: String = obj.call_method0("__str__")?.extract()?;
            let u = uuid::Uuid::parse_str(&uuid_str)
                .map_err(|_| pyo3::exceptions::PyValueError::new_err("Invalid UUID"))?;
            Ok(Some(ValueType::Uuid(u)))
        }
        _ => Ok(None),
    }
}
