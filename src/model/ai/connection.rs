//! Database connection pool management.
//!
//! This module provides a singleton pattern for managing SQLite database connections
//! using a thread-safe connection pool with lazy initialization and automatic migration support.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sqlx::migrate::MigrateError;
use sqlx::pool::PoolConnectionMetadata;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Pool, Sqlite, SqliteConnection, SqlitePool};
use thiserror::Error;
use tracing::debug;

use crate::core::config::AppConfig;

/// Lazily initialized SQLite connection pool wrapped in Arc for thread-safe sharing.
static DB_POOL: Mutex<Option<Arc<SqlitePool>>> = Mutex::new(None);

/// Lock used to synchronize pool initialization to ensure only one thread initializes it.
static INIT_LOCK: Mutex<()> = Mutex::new(());

/// `PoolError` represents the error enum related to error cases
/// that can happen at this layer that establishes db connection
/// we want to have very specific errors at this level so higher level
/// services can potentially react to these specific errors (the context is needed)
/// type clarity of the error is the benefit
#[derive(Debug, Error)]
pub enum PoolError {
    #[error("Pool can not be created, error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("Can not load config, error: {0}")]
    Migration(#[from] MigrateError),
    #[error("Connection not initialized [{reason}]")]
    ConnectionNotInitialized { reason: String },
}

pub struct Connection {
    pub config: Arc<Mutex<AppConfig>>,
    pub config_dir: PathBuf,
}

/// specific result type related to `Connection` abstraction
pub type Result<T> = std::result::Result<T, PoolError>;

impl Connection {
    pub fn new(config: Arc<Mutex<AppConfig>>, config_dir: PathBuf) -> Self {
        Self { config, config_dir }
    }

    pub fn reset_db_pool() {
        let _ = DB_POOL.lock().unwrap().take();
    }

    pub async fn get_db_connection_pool(&self) -> Result<Arc<Pool<Sqlite>>> {
        let _guard = INIT_LOCK.lock().unwrap();

        if let Some(pool) = DB_POOL.lock().unwrap().as_ref() {
            return Ok(pool.clone());
        }

        // IMPORTANT: SQLite does NOT enforce foreign key constraints (including ON DELETE CASCADE)
        // unless PRAGMA foreign_keys = ON is set for every new connection. This is required even if
        // your schema defines foreign keys. The after_connect hook below ensures that foreign key
        // enforcement is enabled for every pooled connection, so that referential integrity and
        // cascade behaviors work as expected throughout the application.

        let db_url = "chat_sessions.db";
        let dbs_dir = self.config_dir.join("dbs");
        if !dbs_dir.exists() {
            // create the dbs directory if does not exist
            std::fs::create_dir_all(&dbs_dir).map_err(|err| {
                PoolError::ConnectionNotInitialized {
                    reason: format!("failed to create dbs directory at {dbs_dir:?}: {err:?}"),
                }
            })?;
        }
        let db_file = dbs_dir.join(db_url);
        let options = SqliteConnectOptions::new()
            .filename(db_file)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(5));
        // set the logging
        // options = options.log_statements(log::LevelFilter::Off);
        let db_pool = SqlitePoolOptions::new()
            .after_connect(enable_sqlite_foreign_keys())
            .connect_with(options)
            .await?;
        let pool = Arc::new(db_pool);
        *DB_POOL.lock().unwrap() = Some(pool.clone());
        run_migrations(&pool).await?;
        Ok(pool)
    }
}

pub async fn run_migrations(pool: &Pool<Sqlite>) -> Result<()> {
    sqlx::migrate!("./migrations").run(pool).await?;
    debug!("Run migrations scripts successful.");
    Ok(())
}

fn normalize_sqlite_file_path(db_url: &std::path::Path) -> std::path::PathBuf {
    let db_url_str = db_url.to_string_lossy();
    if let Some(stripped) = db_url_str.strip_prefix("sqlite://") {
        PathBuf::from(stripped)
    } else {
        db_url.to_path_buf()
    }
}

type SqliteAfterConnect = dyn for<'c> Fn(
        &'c mut SqliteConnection,
        PoolConnectionMetadata,
    ) -> Pin<Box<dyn Future<Output = sqlx::Result<()>> + Send + 'c>>
    + Send
    + Sync;

// Define a reusable callback for after_connect
pub fn enable_sqlite_foreign_keys() -> Box<SqliteAfterConnect> {
    Box::new(|conn, _meta| {
        Box::pin(async move {
            sqlx::query("PRAGMA foreign_keys = ON;")
                .execute(conn)
                .await?;
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::AppConfig;
    use crate::model::test_utils::{acquire_test_lock, reset_db_pool};
    use anyhow::Result;
    use std::path::{Path, PathBuf};
    use tempfile::tempdir;

    fn build_test_config() -> AppConfig {
        AppConfig {
            logging_config: Default::default(),
        }
    }

    #[tokio::test]
    async fn get_db_connection_pool_creates_chat_sessions_db_and_runs_migrations() -> Result<()> {
        let _lock = acquire_test_lock();
        reset_db_pool();

        let temp_dir = tempdir()?;
        let config = build_test_config();
        let connection =
            Connection::new(Arc::new(Mutex::new(config)), temp_dir.path().to_path_buf());

        let pool = connection.get_db_connection_pool().await?;

        let db_file = temp_dir.path().join("dbs").join("chat_sessions.db");
        assert!(
            db_file.exists(),
            "expected database file to be created under config dir"
        );

        let chat_sessions_table_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='chat_sessions'",
        )
        .fetch_one(&*pool)
        .await?;

        assert_eq!(
            chat_sessions_table_count, 1,
            "expecting chat_sessions table to exist"
        );

        Ok(())
    }

    #[tokio::test]
    async fn get_db_connection_pool_reuses_existing_pool() -> Result<()> {
        let _lock = acquire_test_lock();
        reset_db_pool();

        let temp_dir = tempdir()?;
        let config = build_test_config();
        let connection =
            Connection::new(Arc::new(Mutex::new(config)), temp_dir.path().to_path_buf());

        let first_pool = connection.get_db_connection_pool().await?;
        let second_pool = connection.get_db_connection_pool().await?;

        assert!(Arc::ptr_eq(&first_pool, &second_pool));
        Ok(())
    }

    #[test]
    fn normalize_sqlite_file_path_strips_sqlite_url_prefix() {
        let original = Path::new("sqlite://marker/tucan_test.db");
        let normalized = normalize_sqlite_file_path(original);

        assert_eq!(normalized, PathBuf::from("marker/tucan_test.db"));
    }

    #[tokio::test]
    async fn run_migrations_creates_chat_sessions_table() -> Result<()> {
        reset_db_pool();

        let temp_dir = tempdir()?;
        let db_file = temp_dir.path().join("migrations_test.db");
        let options = SqliteConnectOptions::new()
            .filename(db_file.to_string_lossy().to_string())
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);

        let sqlite_pool = SqlitePoolOptions::new()
            .after_connect(enable_sqlite_foreign_keys())
            .connect_with(options)
            .await?;
        let pool = Arc::new(sqlite_pool);

        run_migrations(&*pool).await?;

        let chat_sessions_table_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='chat_sessions'",
        )
        .fetch_one(&*pool)
        .await?;
        assert_eq!(chat_sessions_table_count, 1);

        Ok(())
    }
}
