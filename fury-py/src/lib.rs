use fury_core::schema::registry::SchemaRegistry;
use pyo3::prelude::*;
use std::sync::OnceLock;
mod conversion;
#[cfg(feature = "postgres")]
mod db;
mod errors;
mod models;

use models::BaseModel;

fn runtime_registry() -> &'static SchemaRegistry {
    static REGISTRY: OnceLock<SchemaRegistry> = OnceLock::new();
    REGISTRY.get_or_init(SchemaRegistry::default)
}

#[pymodule]
fn fury(m: &Bound<'_, PyModule>) -> PyResult<()> {
    #[cfg(feature = "postgres")]
    {
        m.add_class::<db::FuryDB>()?;
        m.add_class::<db::SqlNull>()?;
    }
    m.add_class::<BaseModel>()?;
    Ok(())
}
