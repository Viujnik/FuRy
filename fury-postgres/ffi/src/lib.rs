//! Native PostgreSQL calls composed with the database-independent FuRy ABI.

#![deny(unsafe_op_in_unsafe_fn)]

use fury_core::{
    encoder::DecodeLimits,
    error::FuryError,
    schema::registry::{ModelSchema, SchemaRegistry},
};
use fury_ffi::adapter::{
    AbiResult, borrow, boundary, decode_page, field_type, init_output, input_value, model_schema,
};
pub use fury_ffi::*;
use fury_postgres::{DatabasePool, QueryExecutor, SqlValue};
use std::{borrow::Cow, sync::Arc};
use tokio::runtime::{Builder, Runtime};

pub const FURY_DATABASE_ERROR: FuryStatus = 4;

/// One PostgreSQL pool and its Tokio runtime. Native calls wait for completion.
pub struct FuryPostgres {
    executor: Arc<QueryExecutor>,
    runtime: Runtime,
}

#[repr(C)]
pub struct FurySqlArg {
    pub kind: u32,
    pub cell: FuryCell,
}

/// Open a pool. The caller can release the URL bytes after this returns.
///
/// # Safety
/// The nonempty URL must be readable. `output` must be writable, disjoint from
/// the URL and hold no live handle. Use this ABI from ordinary foreign threads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_pg_connect(
    url: FurySlice,
    max_connections: u32,
    output: *mut *mut FuryPostgres,
) -> FuryStatus {
    // SAFETY: the public contract supplies readable input and a writable slot.
    unsafe { connect(url, max_connections, None, output) }
}

/// Open a pool with separate acquisition and statement timeouts in milliseconds.
///
/// # Safety
/// Same requirements as `fury_pg_connect`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_pg_connect_timed(
    url: FurySlice,
    max_connections: u32,
    acquire_ms: u32,
    statement_ms: u32,
    output: *mut *mut FuryPostgres,
) -> FuryStatus {
    // SAFETY: the public contract supplies readable input and a writable slot.
    unsafe {
        connect(
            url,
            max_connections,
            Some((acquire_ms, statement_ms)),
            output,
        )
    }
}

unsafe fn connect(
    url: FurySlice,
    max_connections: u32,
    timeouts: Option<(u32, u32)>,
    output: *mut *mut FuryPostgres,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: the caller owns both the output slot and the URL storage.
        unsafe { init_output(output)? };
        let url = unsafe { text(url, 4096)? };
        if url.is_empty() {
            return Err(FURY_INVALID_ARGUMENT);
        }
        let connection_limit = (max_connections != 0).then_some(max_connections);
        // Several queries can project rows at once without spawning one worker
        // per connection. A single-connection pool still uses one worker.
        const MAX_QUERY_WORKERS: usize = 4;
        let available_workers = std::thread::available_parallelism().map_or(1, |count| count.get());
        let workers = available_workers
            .min(MAX_QUERY_WORKERS)
            .min(connection_limit.unwrap_or(MAX_QUERY_WORKERS as u32) as usize);
        let runtime = Builder::new_multi_thread()
            .worker_threads(workers)
            .enable_all()
            .build()
            .map_err(|_| FURY_DATABASE_ERROR)?;
        let pool = runtime
            .block_on(async {
                match timeouts {
                    Some((acquire_ms, statement_ms)) => {
                        DatabasePool::connect_timed(url, max_connections, acquire_ms, statement_ms)
                            .await
                    }
                    None => DatabasePool::connect_with_limit(url, connection_limit).await,
                }
            })
            .map_err(postgres_status)?;
        let handle = FuryPostgres {
            executor: Arc::new(QueryExecutor::new(pool, SchemaRegistry::default())),
            runtime,
        };
        // SAFETY: the output slot is writable and outlives the call.
        unsafe { output.write(Box::into_raw(Box::new(handle))) };
        Ok(())
    })
}

/// Query PostgreSQL and stream the result into Rust-owned v3 frames.
/// Bind untrusted values in `args`. Applications own SQL text and permissions.
/// The adapter prepares separate statements for distinct parameter type signatures.
///
/// # Safety
/// Both handles must be live. Query, argument descriptors, and nonempty
/// argument slices must be readable until the call returns. `output` must be
/// writable, disjoint from all input, and hold no live allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_pg_fetch_page(
    database: *const FuryPostgres,
    schema: *const FurySchema,
    query: FurySlice,
    args: *const FurySqlArg,
    arg_count: usize,
    max_rows: usize,
    output: *mut FuryBuffer,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: the caller keeps all borrowed handles and storage valid.
        unsafe { init_output(output)? };
        let schema = unsafe { model_schema(schema)? };
        let page = unsafe { query_page(database, schema, query, args, arg_count, max_rows)? };
        let result = FuryBuffer::from_vec(page);
        // SAFETY: the caller owns the output slot.
        unsafe { output.write(result) };
        Ok(())
    })
}

/// Query PostgreSQL for a bounded page of decoded scalar rows. The view and its
/// backing bytes belong to the result handle until `fury_page_free`.
///
/// # Safety
/// The handles and borrowed inputs follow `fury_pg_fetch_page`. `output` must
/// be writable, disjoint from all inputs, and hold no live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_pg_fetch_rows(
    database: *const FuryPostgres,
    schema: *const FurySchema,
    query: FurySlice,
    args: *const FurySqlArg,
    arg_count: usize,
    max_rows: usize,
    output: *mut *mut FuryPage,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: the caller keeps the handles and storage valid for the call.
        unsafe { init_output(output)? };
        if max_rows > DecodeLimits::default().max_collection_items {
            return Err(FURY_INVALID_ARGUMENT);
        }
        let schema = unsafe { model_schema(schema)? };
        let page = unsafe { query_page(database, schema, query, args, arg_count, max_rows)? };
        let page = decode_page(schema, Cow::Owned(page), max_rows)?;
        // SAFETY: the caller owns this output slot and will release the handle.
        unsafe { output.write(Box::into_raw(page)) };
        Ok(())
    })
}

unsafe fn query_page(
    database: *const FuryPostgres,
    schema: &Arc<ModelSchema>,
    query: FurySlice,
    args: *const FurySqlArg,
    arg_count: usize,
    max_rows: usize,
) -> AbiResult<Vec<u8>> {
    // SAFETY: the caller keeps the handle, query, and arguments live until this returns.
    let db = unsafe { database_ref(database)? };
    let query = unsafe { text(query, 1024 * 1024)? };
    let args = unsafe { arguments(args, arg_count)? };
    // Keep socket polling and row projection on a Tokio worker. The worker
    // owns the arguments and SQL rather than borrowing caller storage.
    let executor = Arc::clone(&db.executor);
    let schema = Arc::clone(schema);
    let query = query.to_owned();
    let result = db
        .runtime
        .spawn(async move { executor.fetch_page(&query, args, &schema, max_rows).await });
    db.runtime
        .block_on(result)
        .map_err(|_| FURY_INTERNAL_ERROR)?
        .map_err(postgres_status)
}

fn postgres_status(error: FuryError) -> FuryStatus {
    match error {
        FuryError::Database(_) => FURY_DATABASE_ERROR,
        FuryError::Encoding(_) | FuryError::QueryResultRowMismatch { .. } => FURY_INVALID_ARGUMENT,
        FuryError::InvalidSchema(_)
        | FuryError::TypeMismatch { .. }
        | FuryError::FieldNotFound { .. }
        | FuryError::SchemaNotFound(_) => FURY_INVALID_SCHEMA,
        FuryError::BufferNotFinished | FuryError::BufferAlreadyFinished => FURY_INTERNAL_ERROR,
    }
}

/// Execute a prepared statement and return the number of affected rows.
///
/// # Safety
/// The database handle must be live and all inputs readable until the call
/// returns. `output` must be writable and disjoint from the inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_pg_execute(
    database: *const FuryPostgres,
    query: FurySlice,
    args: *const FurySqlArg,
    arg_count: usize,
    output: *mut u64,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: input and output storage remain valid for this call.
        unsafe { init_output(output)? };
        let db = unsafe { database_ref(database)? };
        let query = unsafe { text(query, 1024 * 1024)? };
        let args = unsafe { arguments(args, arg_count)? };
        let count = db
            .runtime
            .block_on(db.executor.execute_affected(query, args))
            .map_err(postgres_status)?;
        // SAFETY: the caller owns the output slot.
        unsafe { output.write(count) };
        Ok(())
    })
}

/// Release the PostgreSQL pool.
///
/// # Safety
/// Pass a live handle exactly once or pass a null pointer. All queries must
/// have returned. This function must run on an ordinary foreign thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_pg_free(database: *mut FuryPostgres) {
    if !database.is_null() {
        // SAFETY: the caller owns this allocation and is releasing it once.
        let handle = unsafe { Box::from_raw(database) };
        let _ = boundary(|| {
            handle.runtime.block_on(handle.executor.pool().close());
            Ok(())
        });
    }
}

unsafe fn database_ref<'a>(database: *const FuryPostgres) -> AbiResult<&'a FuryPostgres> {
    if !database.is_aligned() {
        return Err(FURY_INVALID_ARGUMENT);
    }
    // SAFETY: the caller owns a live handle throughout the borrow.
    unsafe { database.as_ref() }.ok_or(FURY_INVALID_ARGUMENT)
}

unsafe fn text<'a>(value: FurySlice, max: usize) -> AbiResult<&'a str> {
    // SAFETY: foreign bytes remain readable throughout the call.
    let bytes = unsafe { value.borrow(max)? };
    std::str::from_utf8(bytes).map_err(|_| FURY_INVALID_ARGUMENT)
}

unsafe fn arguments(args: *const FurySqlArg, count: usize) -> AbiResult<Vec<SqlValue>> {
    // PostgreSQL's parameter count is represented by an unsigned 16-bit word.
    let args = unsafe { borrow(args, count, u16::MAX.into())? };
    let mut bytes_left = DecodeLimits::default().max_frame_bytes;
    args.iter()
        .map(|arg| {
            let ty = field_type(arg.kind).ok_or(FURY_INVALID_ARGUMENT)?;
            if arg.cell.state == FURY_NULL {
                return Ok(SqlValue::TypedNull(ty));
            }
            // SAFETY: the caller keeps argument buffers readable.
            let value = unsafe { input_value(&arg.cell, &ty, &mut bytes_left)? };
            SqlValue::try_from(value).map_err(|_| FURY_INVALID_ARGUMENT)
        })
        .collect()
}
