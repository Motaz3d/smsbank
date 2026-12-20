//! Database connection setup and embedded migrations.

use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;

use crate::error::{AppError, AppResult};

/// Connect to the database and run all embedded migrations.
pub async fn connect_and_migrate(database_url: &str) -> AppResult<SqlitePool> {
    let pool = connect(database_url).await?;
    run_migrations(&pool).await?;
    Ok(pool)
}

/// Open a connection pool for the given SQLite URL.
pub async fn connect(database_url: &str) -> AppResult<SqlitePool> {
    let is_memory = database_url.contains(":memory:") || database_url.contains("mode=memory");

    let mut options = SqliteConnectOptions::from_str(database_url)
        .map_err(|e| AppError::Config(format!("invalid DATABASE_URL: {e}")))?
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));

    if !is_memory {
        options = options.journal_mode(SqliteJournalMode::Wal);
    }

    // An in-memory database only exists for as long as its single connection
    // lives, so keep the pool at exactly one connection in that case.
    let max_connections = if is_memory { 1 } else { 8 };
    let pool = SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect_with(options)
        .await?;
    Ok(pool)
}

/// Run the embedded migrations (the `migrations/` folder).
pub async fn run_migrations(pool: &SqlitePool) -> AppResult<()> {
    sqlx::migrate!("./migrations").run(pool).await?;
    Ok(())
}
