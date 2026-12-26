use crate::driver_error;
use fury_core::error::{FuryError, Result};
use sqlx_core::query::query;
use sqlx_core::query_scalar::query_scalar;
use sqlx_core::{Url, connection::ConnectOptions};
use sqlx_postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use std::time::Duration;

/// Database connection pool wrapper.
///
/// Wraps SQLx's concrete `PgPool`: the Postgres driver implements
/// `Decode`/`Type` for chrono/uuid types, which the `Any` driver does not.
#[derive(Clone)]
pub struct DatabasePool {
    inner: PgPool,
}

impl DatabasePool {
    /// Reuses a configured SQLx pool. Clones share connections and shutdown state.
    #[must_use]
    pub fn from_pool(pool: PgPool) -> Self {
        Self { inner: pool }
    }

    /// Creates a new database connection pool.
    ///
    /// # Errors
    ///
    /// Returns an error if the connection fails or the database is unreachable.
    pub async fn connect(connection_string: &str) -> Result<Self> {
        Self::connect_with_limit(connection_string, None).await
    }

    /// Connects with an optional explicit cap for concurrent database connections.
    pub async fn connect_with_limit(
        connection_string: &str,
        max_connections: Option<u32>,
    ) -> Result<Self> {
        Self::build(connection_string, max_connections, None).await
    }

    /// Bound acquisition and PostgreSQL statement execution independently.
    /// All three limits must be in 1..=2147483647. The time limits are in ms.
    /// The caller must preserve the session's statement_timeout.
    pub async fn connect_timed(
        url: &str,
        max_connections: u32,
        acquire_ms: u32,
        statement_ms: u32,
    ) -> Result<Self> {
        if [max_connections, acquire_ms, statement_ms]
            .iter()
            .any(|&value| !(1..=i32::MAX as u32).contains(&value))
        {
            return Err(FuryError::Encoding(
                "PostgreSQL limits must be in 1..=2147483647".into(),
            ));
        }
        Self::build(url, Some(max_connections), Some((acquire_ms, statement_ms))).await
    }

    async fn build(
        connection_string: &str,
        max_connections: Option<u32>,
        timeouts: Option<(u32, u32)>,
    ) -> Result<Self> {
        let mut options = PgPoolOptions::new();
        if let Some(max) = max_connections {
            if max == 0 {
                return Err(FuryError::Database(
                    "max_connections must be positive".into(),
                ));
            }
            options = options.max_connections(max);
        }
        let configuration_error = |error| {
            if timeouts.is_some() {
                FuryError::Encoding("invalid PostgreSQL connection configuration".into())
            } else {
                driver_error(error)
            }
        };
        let url = Url::parse(connection_string)
            .map_err(|error| configuration_error(sqlx_core::Error::config(error)))?;
        let mut connection = PgConnectOptions::from_url(&url).map_err(configuration_error)?;
        if let Some((acquire_ms, statement_ms)) = timeouts {
            // SQLx merges PGOPTIONS, options and options[key]. A bare URL
            // parameter would otherwise be silently ignored by the driver.
            if url
                .query_pairs()
                .any(|(key, _)| key.eq_ignore_ascii_case("statement_timeout"))
                || connection.get_options().is_some_and(has_statement_timeout)
            {
                return Err(FuryError::Encoding(
                    "duplicate PostgreSQL statement_timeout".into(),
                ));
            }
            connection = connection.options([("statement_timeout", statement_ms)]);
            options = options
                .acquire_timeout(Duration::from_millis(u64::from(acquire_ms)))
                .after_connect(move |conn, _| Box::pin(async move {
                    // pg_settings reports the numeric value in ms, even when
                    // SHOW would format it in seconds, minutes or hours.
                    let effective: i64 = query_scalar(
                        "SELECT setting::bigint FROM pg_catalog.pg_settings WHERE name = 'statement_timeout' AND unit = 'ms'",
                    ).fetch_one(conn).await?;
                    if effective != i64::from(statement_ms) {
                        return Err(sqlx_core::Error::Protocol("PostgreSQL statement_timeout mismatch".into()));
                    }
                    Ok(())
                }));
        }
        let pool = options
            .connect_with(connection)
            .await
            .map_err(driver_error)?;
        Ok(Self::from_pool(pool))
    }

    /// Stop new acquisitions and wait for outstanding leases across all clones.
    pub async fn close(&self) {
        self.inner.close().await;
    }

    /// Returns a reference to the underlying SQLx pool.
    #[must_use]
    pub fn inner(&self) -> &PgPool {
        &self.inner
    }

    /// Checks if the database connection pool is healthy.
    pub async fn is_healthy(&self) -> bool {
        query("SELECT 1").execute(&self.inner).await.is_ok()
    }

    /// Checks whether an open pool has an idle connection or space to open one.
    /// This does no network I/O. Use `is_healthy` to probe PostgreSQL.
    pub fn is_healthy_lightweight(&self) -> bool {
        !self.inner.is_closed()
            && (self.inner.num_idle() > 0
                || self.inner.size() < self.inner.options().get_max_connections())
    }
}

fn has_statement_timeout(options: &str) -> bool {
    // PostgreSQL accepts -c name=value, -cname=value and --name=value.
    // Backslashes escape characters in startup options.
    options
        .replace('\\', "")
        .split_ascii_whitespace()
        .any(|word| {
            let assignment = word
                .strip_prefix("-c")
                .or_else(|| word.strip_prefix("--"))
                .unwrap_or(word);
            assignment.split_once('=').is_some_and(|(key, _)| {
                key.replace('-', "_")
                    .eq_ignore_ascii_case("statement_timeout")
            })
        })
}

impl std::fmt::Debug for DatabasePool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabasePool")
            .field("pool_size", &self.inner.size())
            .field("idle_connections", &self.inner.num_idle())
            .finish()
    }
}
