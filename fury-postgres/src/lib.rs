//! Bridges PostgreSQL result streams and the database-independent FuRy codec.

mod args;
mod executor;
mod pool;
mod projection;

pub use args::SqlValue;
pub use executor::QueryExecutor;
pub use pool::DatabasePool;

fn driver_error(error: sqlx_core::Error) -> fury_core::error::FuryError {
    use sqlx_core::Error;

    // PostgreSQL may put parameter values in its error text. Forward only
    // its machine-readable code and messages chosen by this adapter.
    let message = match error {
        Error::Database(error) => {
            if let Some(code) = error.code().filter(|code| {
                code.len() == 5
                    && code
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            }) {
                return fury_core::error::FuryError::Database(
                    format!("PostgreSQL rejected the request (SQLSTATE {code})").into(),
                );
            }
            "PostgreSQL rejected the request"
        }
        Error::Configuration(_) => "invalid PostgreSQL connection configuration",
        Error::Tls(_) => "PostgreSQL TLS handshake failed",
        Error::Io(_) => "PostgreSQL connection I/O failed",
        Error::PoolTimedOut => "timed out waiting for a PostgreSQL connection",
        Error::PoolClosed => "PostgreSQL connection pool is closed",
        _ => "PostgreSQL request failed",
    };
    fury_core::error::FuryError::Database(message.into())
}
