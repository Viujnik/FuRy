use crate::driver_error;
use fury_core::error::{FuryError, Result};
use sqlx_core::query::query;
use sqlx_postgres::{PgPool, PgPoolOptions};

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
        let mut options = PgPoolOptions::new();
        if let Some(max) = max_connections {
            if max == 0 {
                return Err(FuryError::Database(
                    "max_connections must be positive".into(),
                ));
            }
            options = options.max_connections(max);
        }
        let pool = options
            .connect(connection_string)
            .await
            .map_err(driver_error)?;
        Ok(Self::from_pool(pool))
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

impl std::fmt::Debug for DatabasePool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabasePool")
            .field("pool_size", &self.inner.size())
            .field("idle_connections", &self.inner.num_idle())
            .finish()
    }
}
