//! Project typed ClickHouse rows into a bounded FuRy page.

use clickhouse::{Row, RowRead, query::Query};
use fury_core::{
    encoder::{DecodeLimits, page::PageWriter, row::ProjectedValue},
    error::{FuryError, Result as WireResult},
    schema::registry::{FieldSchema, ModelSchema},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Wire(#[from] FuryError),
    #[error(transparent)]
    Driver(#[from] clickhouse::error::Error),
}

/// Read a typed cursor using the caller's driver configuration and bound values.
/// The cursor uses the driver's validated RowBinary format by default.
/// The caller controls ordering, server limits and deadlines. The local row
/// bound rejects excess rows, including the first row when `max_rows` is zero.
/// The projection borrows from the current row only until the append completes.
/// An error drops the cursor and the unfinished page.
pub async fn fetch_page<R, F>(
    query: Query,
    schema: &ModelSchema,
    max_rows: usize,
    limits: &DecodeLimits,
    mut project: F,
) -> Result<Vec<u8>, Error>
where
    R: Row + RowRead,
    F: for<'row, 'input> FnMut(
        &'row R::Value<'input>,
        &FieldSchema,
    ) -> WireResult<ProjectedValue<'row>>,
{
    let mut page = PageWriter::new(schema, max_rows, limits)?;
    let mut cursor = query.fetch::<R>()?;
    while let Some(row) = cursor.next().await? {
        page.push(|field| project(&row, field))?;
    }
    Ok(page.finish())
}

/// Encode rows already obtained by the application with the same projection.
pub fn encode_rows<'a, R: 'a>(
    rows: impl IntoIterator<Item = &'a R>,
    schema: &ModelSchema,
    max_rows: usize,
    limits: &DecodeLimits,
    mut project: impl for<'row> FnMut(&'row R, &FieldSchema) -> WireResult<ProjectedValue<'row>>,
) -> WireResult<Vec<u8>> {
    let mut page = PageWriter::new(schema, max_rows, limits)?;
    for row in rows {
        page.push(|field| project(row, field))?;
    }
    Ok(page.finish())
}
