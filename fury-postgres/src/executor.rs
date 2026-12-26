use crate::projection::{borrow_value, extract_at, projection_ordinals};
use crate::{DatabasePool, SqlValue, driver_error};
use fury_core::encoder::{DecodeLimits, buffer::BinaryRecord, page::PageWriter};
use fury_core::error::{FuryError, Result};
use fury_core::schema::registry::{ModelSchema, SchemaRegistry};
use futures_util::TryStreamExt;
use sqlx_core::{
    arguments::Arguments,
    query::{Query, query_with},
    sql_str::AssertSqlSafe,
};
use sqlx_postgres::{PgArguments, PgRow, Postgres};
use std::fmt::Write as _;
use std::sync::Arc;

/// Executes PostgreSQL queries with bound parameters and projects rows into FuRy records.
pub struct QueryExecutor {
    pool: DatabasePool,
    schema_registry: SchemaRegistry,
}

impl QueryExecutor {
    /// Creates a new query executor with the given pool and schema registry.
    #[must_use]
    pub fn new(pool: DatabasePool, schema_registry: SchemaRegistry) -> Self {
        Self {
            pool,
            schema_registry,
        }
    }

    // Keep argument binding consistent for raw queries, projections and commands.
    fn prepare_query<'query>(
        &self,
        query: &'query str,
        args: Vec<SqlValue>,
    ) -> Result<Query<'query, Postgres, PgArguments>> {
        let mut query_args = PgArguments::default();
        if args.len() > usize::from(u16::MAX) {
            return Err(FuryError::Encoding("too many PostgreSQL arguments".into()));
        }
        if args.is_empty() {
            return Ok(query_with(AssertSqlSafe(query), query_args));
        }
        // SQLx 0.9 keys prepared statements by SQL text, while PostgreSQL
        // binds binary values according to the prepared parameter types.
        // Include only those type OIDs in a trailing comment so the same
        // SQL can be prepared for distinct signatures. The newline keeps
        // the signature outside any trailing line comment in the query.
        const MARKER: &str = "\n/* FuRy parameter types:";
        const END: &str = " */";
        // A space and at most ten decimal digits per u32 OID.
        const OID_TEXT_MAX: usize = 11;
        let mut statement = String::with_capacity(
            query.len() + MARKER.len() + OID_TEXT_MAX * args.len() + END.len(),
        );
        statement.push_str(query);
        statement.push_str(MARKER);
        query_args.reserve(args.len(), 0);
        for arg in args {
            let oid = arg
                .bind_with_oid(&mut query_args)
                .map_err(|_| FuryError::Encoding("failed to bind PostgreSQL argument".into()))?;
            write!(statement, " {oid}").expect("writing to a String is infallible");
        }
        statement.push_str(END);
        Ok(query_with::<Postgres, PgArguments>(
            AssertSqlSafe(statement),
            query_args,
        ))
    }

    /// Collects native driver rows without a result bound or projection checks.
    /// This low-level escape hatch is outside the bounded SDK profile.
    ///
    /// # Errors
    ///
    /// Returns an error if the query fails to execute or arguments cannot be bound.
    pub async fn execute_raw(&self, query: &str, args: Vec<SqlValue>) -> Result<Vec<PgRow>> {
        let rows = self
            .prepare_query(query, args)?
            .fetch_all(self.pool.inner())
            .await
            .map_err(driver_error)?;
        Ok(rows)
    }

    /// Streams a query and returns its single row as a finished record.
    ///
    /// Counts all rows while holding only the first one so the result reports
    /// the exact cardinality even when a query returns many rows.
    ///
    /// # Errors
    ///
    /// Returns a row-count mismatch for zero or multiple rows. Argument, driver,
    /// projection and encoding errors propagate to the caller.
    pub async fn fetch_record(
        &self,
        query: &str,
        args: Vec<SqlValue>,
        schema: &Arc<ModelSchema>,
    ) -> Result<BinaryRecord> {
        validate_model(schema)?;
        let mut rows = self.prepare_query(query, args)?.fetch(self.pool.inner());
        let Some(first) = rows.try_next().await.map_err(driver_error)? else {
            return Err(FuryError::QueryResultRowMismatch {
                expected: 1,
                actual: 0,
            });
        };
        let mut actual = 1usize;
        while rows.try_next().await.map_err(driver_error)?.is_some() {
            actual = actual
                .checked_add(1)
                .ok_or_else(|| FuryError::Encoding("query row count exceeds usize".into()))?;
        }
        if actual != 1 {
            return Err(FuryError::QueryResultRowMismatch {
                expected: 1,
                actual,
            });
        }
        let ordinals = projection_ordinals(&first, schema)?;
        let mut record = Self::encode_row(&first, schema, &ordinals)?;
        record.finish()?;
        Ok(record)
    }

    /// Streams a query into finished records in database output order.
    ///
    /// The aggregate page budget still applies. A supplied `max_rows` can
    /// lower the row limit. Use an SQL limit or server-side timeout to bound
    /// work in PostgreSQL.
    ///
    /// # Errors
    ///
    /// Returns an error if a row would exceed the limit, a projected value
    /// is invalid or PostgreSQL fails. The result is only returned in full.
    pub async fn fetch_records(
        &self,
        query: &str,
        args: Vec<SqlValue>,
        schema: &Arc<ModelSchema>,
        max_rows: Option<usize>,
    ) -> Result<Vec<BinaryRecord>> {
        let limits = DecodeLimits::default();
        let max_rows = max_rows.unwrap_or(limits.max_collection_items);
        let row_limit = result_page(schema, max_rows, &limits)?.remaining_rows();
        let mut remaining_bytes = limits.max_frame_bytes;
        let mut rows = self.prepare_query(query, args)?.fetch(self.pool.inner());
        let mut records = Vec::new();
        let mut ordinals = None;
        while let Some(row) = rows.try_next().await.map_err(driver_error)? {
            if records.len() >= row_limit {
                return Err(FuryError::Encoding("query exceeds row limit".into()));
            }
            if ordinals.is_none() {
                ordinals = Some(projection_ordinals(&row, schema)?);
            }
            let mut record = Self::encode_row(&row, schema, ordinals.as_deref().unwrap())?;
            record.finish()?;
            remaining_bytes = remaining_bytes
                .checked_sub(record.len())
                .ok_or_else(|| FuryError::Encoding("query exceeds byte limit".into()))?;
            records.push(record);
        }
        Ok(records)
    }

    /// Streams one result set into a bounded page, in the order produced by the query.
    /// Exceeding a limit fails the entire page. Applications can use LIMIT and keyset
    /// pagination to control database-side work as well.
    pub async fn fetch_page(
        &self,
        query: &str,
        args: Vec<SqlValue>,
        schema: &Arc<ModelSchema>,
        max_rows: usize,
    ) -> Result<Vec<u8>> {
        let limits = DecodeLimits::default();
        let mut page = result_page(schema, max_rows, &limits)?;
        let mut rows = self.prepare_query(query, args)?.fetch(self.pool.inner());
        let mut ordinals = None;
        while let Some(row) = rows.try_next().await.map_err(driver_error)? {
            if ordinals.is_none() {
                if page.remaining_rows() == 0 {
                    return Err(FuryError::Encoding("page row limit exceeded".into()));
                }
                ordinals = Some(projection_ordinals(&row, schema)?);
            }
            let mut columns = ordinals.as_ref().unwrap().iter().copied();
            page.push(|field| {
                let column = columns.next().expect("one ordinal per schema field");
                borrow_value(&row, column, field)
            })?;
        }
        Ok(page.finish())
    }

    /// Executes a statement and returns the driver-reported affected row count.
    ///
    /// Unlike `execute_raw` (`fetch_all`), this uses sqlx `execute()`, which for
    /// INSERT/UPDATE/DELETE without RETURNING returns `rows_affected()` instead
    /// of an empty rowset.
    ///
    /// # Errors
    ///
    /// Returns an error if the query fails to execute or arguments cannot be bound.
    pub async fn execute_affected(&self, query: &str, args: Vec<SqlValue>) -> Result<u64> {
        let result = self
            .prepare_query(query, args)?
            .execute(self.pool.inner())
            .await
            .map_err(driver_error)?;
        Ok(result.rows_affected())
    }

    /// Converts one driver row to an open binary record using the supplied schema.
    /// Call `finish` on the record before reading its frame bytes.
    ///
    /// # Errors
    ///
    /// Returns an error if field extraction or type conversion fails.
    pub fn row_to_buffer(&self, row: &PgRow, schema: &Arc<ModelSchema>) -> Result<BinaryRecord> {
        validate_model(schema)?;
        let ordinals = projection_ordinals(row, schema)?;
        Self::encode_row(row, schema, &ordinals)
    }

    fn encode_row(
        row: &PgRow,
        schema: &Arc<ModelSchema>,
        ordinals: &[usize],
    ) -> Result<BinaryRecord> {
        let mut builder = BinaryRecord::new(Arc::clone(schema));

        for (&column, field) in ordinals.iter().zip(schema.fields()) {
            let value = extract_at(row, column, field.name(), field.field_type())?;
            builder.set_field(field.name(), value)?;
        }

        Ok(builder)
    }

    /// Returns a reference to the schema registry.
    #[must_use]
    pub fn schema_registry(&self) -> &SchemaRegistry {
        &self.schema_registry
    }

    /// Returns a reference to the database pool.
    #[must_use]
    pub fn pool(&self) -> &DatabasePool {
        &self.pool
    }
}

fn check_scalar_fields(schema: &ModelSchema) -> Result<()> {
    if schema.fields().is_empty()
        || schema
            .fields()
            .iter()
            .any(|field| field.field_type().is_collection())
    {
        return Err(FuryError::InvalidSchema(
            "PostgreSQL requires a nonempty scalar model".into(),
        ));
    }
    Ok(())
}

fn validate_model(schema: &ModelSchema) -> Result<()> {
    schema.validate()?;
    check_scalar_fields(schema)
}

fn result_page<'a>(
    schema: &'a ModelSchema,
    max_rows: usize,
    limits: &'a DecodeLimits,
) -> Result<PageWriter<'a>> {
    if max_rows > limits.max_collection_items {
        return Err(FuryError::Encoding("invalid PostgreSQL row limit".into()));
    }
    check_scalar_fields(schema)?;
    PageWriter::new(schema, max_rows, limits)
}
