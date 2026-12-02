//! Database bootstrap: the hub rule for choosing a backend.
//!   `DATABASE_URL=postgres`://...  -> Postgres
//!   `DATABASE_URL=sqlite`:...      -> that SQLite file
//!   unset                        -> create ./data/<service>.db and log where it is
use std::{path::Path, str::FromStr, time::Duration};

use sqlx::{
    PgPool, SqlitePool,
    postgres::PgPoolOptions,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

use crate::messaging::BoxError;

#[derive(Clone)]
pub enum Db {
    Sqlite(SqlitePool),
    Postgres(PgPool),
}

pub async fn connect(
    database_url: Option<&str>,
    default_sqlite_file: &Path,
) -> Result<Db, BoxError> {
    match database_url {
        Some(url) if url.starts_with("postgres://") || url.starts_with("postgresql://") => {
            let pool = PgPoolOptions::new()
                .max_connections(10)
                .connect(url)
                .await?;
            sqlx::migrate!("../../migrations/postgres")
                .run(&pool)
                .await?;
            tracing::info!(backend = "postgres", "database ready");
            Ok(Db::Postgres(pool))
        }
        Some(url) if url.starts_with("sqlite:") => {
            let pool = sqlite_pool(SqliteConnectOptions::from_str(url)?).await?;
            tracing::info!(backend = "sqlite", url, "database ready");
            Ok(Db::Sqlite(pool))
        }
        Some(_) => Err("DATABASE_URL must start with postgres://, postgresql:// or sqlite:".into()),
        None => {
            if let Some(dir) = default_sqlite_file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let pool =
                sqlite_pool(SqliteConnectOptions::new().filename(default_sqlite_file)).await?;
            tracing::warn!(
                backend = "sqlite", file = %default_sqlite_file.display(),
                "DATABASE_URL is not set; using a local SQLite file"
            );
            Ok(Db::Sqlite(pool))
        }
    }
}

async fn sqlite_pool(options: SqliteConnectOptions) -> Result<SqlitePool, BoxError> {
    // sqlx does not enable WAL by default. WAL + synchronous=NORMAL is the
    // standard durable-enough, concurrent-readers setup for a server.
    let options = options
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;
    sqlx::migrate!("../../migrations/sqlite").run(&pool).await?;
    Ok(pool)
}

impl Db {
    /// Report this pool's connections on `/metrics`.
    pub fn observe(&self, telemetry: &crate::telemetry::Telemetry) {
        match self.clone() {
            Self::Sqlite(pool) => {
                let p = pool.clone();
                telemetry.observe_pool(move || p.size(), move || pool.num_idle());
            }
            Self::Postgres(pool) => {
                let p = pool.clone();
                telemetry.observe_pool(move || p.size(), move || pool.num_idle());
            }
        }
    }
}

/// `/health` check: can we run a query? Critical: without the database the
/// service cannot do anything useful.
pub struct DbHealth(pub Db);

#[async_trait::async_trait]
impl crate::health::HealthCheck for DbHealth {
    fn name(&self) -> &'static str {
        "database"
    }
    fn critical(&self) -> bool {
        true
    }
    async fn check(&self) -> Result<(), BoxError> {
        match &self.0 {
            Db::Sqlite(pool) => sqlx::query("SELECT 1").execute(pool).await.map(|_| ())?,
            Db::Postgres(pool) => sqlx::query("SELECT 1").execute(pool).await.map(|_| ())?,
        }
        Ok(())
    }
}
