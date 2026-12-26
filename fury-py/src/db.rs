use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyList};
use pyo3_async_runtimes::tokio::future_into_py;
use std::sync::Arc;

use crate::conversion::python_to_sql_value;
use crate::errors::fury_error_to_pyerr;
use crate::models::{create_py_model_instance, model_schema, parse_python_type};
use crate::runtime_registry;
use fury_core::schema::registry::FieldType;
use fury_postgres::{DatabasePool, QueryExecutor, SqlValue};

/// Bind SQL NULL using the same scalar type annotation as a FuRy model.
#[pyclass(frozen)]
pub(crate) struct SqlNull(pub(crate) FieldType);

#[pymethods]
impl SqlNull {
    #[new]
    fn new(annotation: &Bound<'_, PyAny>) -> PyResult<Self> {
        let (ty, _) = parse_python_type(annotation)?;
        if matches!(
            ty,
            FieldType::List(_) | FieldType::Map(..) | FieldType::Object(_)
        ) {
            return Err(pyo3::exceptions::PyTypeError::new_err(
                "SQL NULL requires a scalar type",
            ));
        }
        Ok(Self(ty))
    }
}

/// Database connection and query executor for Python.
///
/// Provides async database operations with FuRy's binary serialization.
/// Wraps SQLx connection pool and query executor for Python integration.
///
/// # Examples
///
/// ```python
/// from fury import FuryDB
///
/// db = FuryDB.connect("postgresql://user:pass@localhost/db")
/// user = await db.fetch_one(UserModel, "SELECT * FROM users WHERE id = $1", [1])
/// ```
#[pyclass]
pub struct FuryDB {
    executor: Arc<QueryExecutor>,
}

#[pymethods]
impl FuryDB {
    /// Creates a new database connection pool.
    ///
    /// # Arguments
    ///
    /// * `connection_string` — PostgreSQL connection URL (e.g., "postgresql://user:pass@localhost/db")
    ///
    /// # Errors
    ///
    /// Returns `RuntimeError` if the connection fails or the database is unreachable.
    #[staticmethod]
    #[pyo3(signature = (connection_string, *, max_connections=None))]
    fn connect(
        py: Python<'_>,
        connection_string: &str,
        max_connections: Option<u32>,
    ) -> PyResult<Self> {
        let pool = py
            .detach(|| {
                pyo3_async_runtimes::tokio::get_runtime().block_on(
                    DatabasePool::connect_with_limit(connection_string, max_connections),
                )
            })
            .map_err(fury_error_to_pyerr)?;

        Ok(Self::from_pool(pool))
    }

    /// Open a pool synchronously with independent acquisition and statement limits in ms.
    #[staticmethod]
    fn connect_timed(
        py: Python<'_>,
        url: &str,
        max_connections: u32,
        acquire_ms: u32,
        statement_ms: u32,
    ) -> PyResult<Self> {
        let pool = py
            .detach(|| {
                pyo3_async_runtimes::tokio::get_runtime().block_on(DatabasePool::connect_timed(
                    url,
                    max_connections,
                    acquire_ms,
                    statement_ms,
                ))
            })
            .map_err(fury_error_to_pyerr)?;
        Ok(Self::from_pool(pool))
    }

    /// Stop new acquisitions and drain leases. Safe to await again after cancellation.
    fn close<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let pool = self.executor.pool().clone();
        future_into_py(py, async move {
            pool.close().await;
            Ok(())
        })
    }

    /// Fetches a single row from the database and converts it to a Python model instance.
    ///
    /// # Arguments
    ///
    /// * `model_class` — a FuRy model class with fields matching the SQL aliases
    /// * `query` — SQL query with `$1`, `$2`, etc. placeholders
    /// * `args` — Optional list of query arguments
    ///
    /// # Errors
    ///
    /// - `ValueError` if query returns 0 or more than 1 row
    /// - `ValueError` if schema is not found
    /// - `RuntimeError` if database query fails
    #[pyo3(name = "fetch_one", signature = (model_class, query, args=None))]
    fn py_fetch_one<'py>(
        &self,
        py: Python<'py>,
        model_class: Bound<'py, PyAny>,
        query: String,
        args: Option<Bound<'py, PyList>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let schema = model_schema(&model_class)?;
        let sql_args = parse_sql_args(args)?;
        let executor = Arc::clone(&self.executor);

        let model_class_py: Py<PyAny> = model_class.unbind();

        future_into_py(py, async move {
            let record = executor
                .fetch_record(&query, sql_args, &schema)
                .await
                .map_err(fury_error_to_pyerr)?;

            Python::attach(|py| create_py_model_instance(model_class_py.bind(py), record))
        })
    }

    /// Return a list of model instances in query order.
    /// Bind values through args. Exceeding the page budget or a supplied
    /// max_rows limit raises ValueError without returning partial results.
    /// SQL or connection failures raise RuntimeError.
    #[pyo3(name = "fetch_all", signature = (model_class, query, args=None, *, max_rows=None))]
    fn py_fetch_all<'py>(
        &self,
        py: Python<'py>,
        model_class: Bound<'py, PyAny>,
        query: String,
        args: Option<Bound<'py, PyList>>,
        #[pyo3(from_py_with = optional_row_limit)] max_rows: Option<usize>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let schema = model_schema(&model_class)?;
        let sql_args = parse_sql_args(args)?;
        let executor = Arc::clone(&self.executor);

        let model_class_py: Py<PyAny> = model_class.unbind();

        future_into_py(py, async move {
            let records = executor
                .fetch_records(&query, sql_args, &schema, max_rows)
                .await
                .map_err(fury_error_to_pyerr)?;

            Python::attach(|py| -> PyResult<Py<PyAny>> {
                let model_class_bound = model_class_py.bind(py);
                let list = PyList::empty(py);

                for record in records {
                    let instance = create_py_model_instance(model_class_bound, record)?;
                    list.append(instance.bind(py))?;
                }

                Ok(list.into_any().unbind())
            })
        })
    }

    /// Streams a query into a bounded binary page without materializing Python row models.
    /// Each row uses the same frame as a single model.
    #[pyo3(name = "fetch_page", signature = (model_class, query, args=None, *, max_rows=1000))]
    fn py_fetch_page<'py>(
        &self,
        py: Python<'py>,
        model_class: Bound<'py, PyAny>,
        query: String,
        args: Option<Bound<'py, PyList>>,
        #[pyo3(from_py_with = row_limit)] max_rows: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        let schema = model_schema(&model_class)?;
        let executor = Arc::clone(&self.executor);
        let sql_args = parse_sql_args(args)?;
        future_into_py(py, async move {
            let bytes = executor
                .fetch_page(&query, sql_args, &schema, max_rows)
                .await
                .map_err(fury_error_to_pyerr)?;
            Ok(Python::attach(|py| PyBytes::new(py, &bytes).unbind()))
        })
    }

    /// Executes a SQL query and returns the number of affected rows.
    ///
    /// # Arguments
    ///
    /// * `query` — SQL query with `$1`, `$2`, etc. placeholders
    /// * `args` — Optional list of query arguments
    ///
    /// # Errors
    ///
    /// - `RuntimeError` if database query fails
    #[pyo3(name = "execute", signature = (query, args=None))]
    fn py_execute<'py>(
        &self,
        py: Python<'py>,
        query: String,
        args: Option<Bound<'py, PyList>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let sql_args = parse_sql_args(args)?;
        let executor = Arc::clone(&self.executor);

        future_into_py(py, async move {
            let affected = executor
                .execute_affected(&query, sql_args)
                .await
                .map_err(fury_error_to_pyerr)?;

            Python::attach(|py| -> PyResult<Py<PyAny>> {
                let py_int = affected.into_pyobject(py)?;
                Ok(py_int.into_any().unbind())
            })
        })
    }
}

impl FuryDB {
    fn from_pool(pool: DatabasePool) -> Self {
        let registry = runtime_registry().clone();
        let executor = Arc::new(QueryExecutor::new(pool, registry));
        Self { executor }
    }
}

fn optional_row_limit(value: &Bound<'_, PyAny>) -> PyResult<Option<usize>> {
    if value.is_none() {
        return Ok(None);
    }
    row_limit(value).map(Some)
}

fn row_limit(value: &Bound<'_, PyAny>) -> PyResult<usize> {
    value.extract::<usize>().map_err(|error| {
        if error.is_instance_of::<pyo3::exceptions::PyOverflowError>(value.py()) {
            return pyo3::exceptions::PyValueError::new_err("invalid PostgreSQL row limit");
        }
        error
    })
}

/// Converts a Python list of arguments to a vector of `SqlValue`.
fn parse_sql_args(args: Option<Bound<'_, PyList>>) -> PyResult<Vec<SqlValue>> {
    args.map(|list| {
        if list.len() > usize::from(u16::MAX) {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "too many PostgreSQL arguments",
            ));
        }
        list.iter()
            .map(|arg| python_to_sql_value(&arg))
            .collect::<PyResult<Vec<_>>>()
    })
    .unwrap_or_else(|| Ok(Vec::new()))
}
