//! Database bootstrap: the hub rule for choosing a backend.
//!   `DATABASE_URL=postgres://`...          -> Postgres
//!   `DATABASE_URL=sqlite:`...              -> that SQLite file
//!   `DATABASE_URL=libsql://`... / https:// -> libSQL over HTTP (Bunny Database),
//!                                           token in `DATABASE_AUTH_TOKEN`
//!   unset                                -> create ./data/<service>.db and log where it is
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: the template's `scripts/prune.sh` deletes the backends a
//! project does not keep. Keep the markers when editing.
// db:libsql:begin
// db:libsql:end

use crate::messaging::BoxError;

#[derive(Clone)]
pub enum Db {
    // db:sqlite:begin
    Sqlite(sqlx::SqlitePool),
    // db:sqlite:end
    // db:postgres:begin
    Postgres(sqlx::PgPool),
    // db:postgres:end
    // db:libsql:begin
    /// libSQL over HTTP: one `Database`, opened at startup and shared. It
    /// holds the HTTP client and its open TCP connections; `connect()` per
    /// operation is free (the `libsql-remote-pooled` fork, see Cargo.toml).
    Libsql(std::sync::Arc<libsql::Database>),
    // db:libsql:end
}

/// The `DATABASE_URL` prefixes this build understands.
pub const SCHEMES: &[&str] = &[
    // db:postgres:begin
    "postgres://",
    "postgresql://",
    // db:postgres:end
    // db:sqlite:begin
    "sqlite:",
    // db:sqlite:end
    // db:libsql:begin
    "libsql://",
    "https://",
    "http://",
    // db:libsql:end
];

/// What `connect` needs, read from the environment by the composition root.
/// No `Debug`: it holds secrets (a Postgres URL's password, the token).
#[derive(Clone)]
pub struct DbConfig {
    /// `DATABASE_URL`. Never logged.
    pub url: Option<String>,
    // db:libsql:begin
    /// `DATABASE_AUTH_TOKEN`: bearer token for libSQL. Secret, never logged.
    pub auth_token: Option<String>,
    // db:libsql:end
    // db:sqlite:begin
    /// The SQLite file used when `url` is unset.
    pub default_sqlite_file: std::path::PathBuf,
    // db:sqlite:end
}

impl DbConfig {
    pub fn new(url: Option<&str>) -> Self {
        Self {
            url: url.map(str::to_owned),
            // db:libsql:begin
            auth_token: None,
            // db:libsql:end
            // db:sqlite:begin
            default_sqlite_file: "./data/app.db".into(),
            // db:sqlite:end
        }
    }

    // db:libsql:begin
    #[must_use]
    pub fn with_auth_token(mut self, token: Option<&str>) -> Self {
        self.auth_token = token.map(str::to_owned);
        self
    }
    // db:libsql:end

    // db:sqlite:begin
    #[must_use]
    pub fn with_default_sqlite_file(mut self, file: impl Into<std::path::PathBuf>) -> Self {
        self.default_sqlite_file = file.into();
        self
    }
    // db:sqlite:end
}

/// Connect to the backend `DATABASE_URL` names and apply its migrations.
pub async fn connect(config: &DbConfig) -> Result<Db, BoxError> {
    let Some(url) = config.url.as_deref() else {
        // db:sqlite:begin
        return connect_default_sqlite(&config.default_sqlite_file).await;
        // db:sqlite:end
        // db:postgres,libsql:enable return Err("DATABASE_URL is not set; it is required".into());
    };
    // db:postgres:begin
    if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        let pool = connect_postgres(url).await?;
        tracing::info!(backend = "postgres", "database ready");
        return Ok(Db::Postgres(pool));
    }
    // db:postgres:end
    // db:sqlite:begin
    if url.starts_with("sqlite:") {
        let options = <sqlx::sqlite::SqliteConnectOptions as std::str::FromStr>::from_str(url)?;
        let pool = connect_sqlite(options).await?;
        tracing::info!(backend = "sqlite", url, "database ready");
        return Ok(Db::Sqlite(pool));
    }
    // db:sqlite:end
    // db:libsql:begin
    if ["libsql://", "https://", "http://"]
        .iter()
        .any(|p| url.starts_with(p))
    {
        let db = connect_libsql(url, config.auth_token.as_deref()).await?;
        // Neither the URL nor the token is logged.
        tracing::info!(backend = "libsql", "database ready");
        return Ok(Db::Libsql(db));
    }
    // db:libsql:end
    Err(format!("DATABASE_URL must start with {}", SCHEMES.join(", ")).into())
}

// db:postgres:begin
/// A Postgres pool with the migrations applied.
pub async fn connect_postgres(url: &str) -> Result<sqlx::PgPool, BoxError> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(url)
        .await?;
    sqlx::migrate!("../../migrations/postgres")
        .run(&pool)
        .await?;
    Ok(pool)
}
// db:postgres:end

// db:sqlite:begin
async fn connect_default_sqlite(file: &std::path::Path) -> Result<Db, BoxError> {
    let pool = connect_sqlite_file(file).await?;
    tracing::warn!(
        backend = "sqlite", file = %file.display(),
        "DATABASE_URL is not set; using a local SQLite file"
    );
    Ok(Db::Sqlite(pool))
}

/// A SQLite pool on `file` (created with its directory if missing), with the
/// production pragmas and the migrations applied.
pub async fn connect_sqlite_file(file: &std::path::Path) -> Result<sqlx::SqlitePool, BoxError> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    connect_sqlite(sqlx::sqlite::SqliteConnectOptions::new().filename(file)).await
}

pub async fn connect_sqlite(
    options: sqlx::sqlite::SqliteConnectOptions,
) -> Result<sqlx::SqlitePool, BoxError> {
    use sqlx::sqlite::{SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
    // sqlx does not enable WAL by default. WAL + synchronous=NORMAL is the
    // standard durable-enough, concurrent-readers setup for a server.
    let options = options
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;
    sqlx::migrate!("../../migrations/sqlite").run(&pool).await?;
    Ok(pool)
}
// db:sqlite:end

// db:libsql:begin
/// libSQL over HTTP (`libsql://`, `https://`, or `http://` for a local
/// libsql-server), with the SQLite migrations applied by the libSQL runner.
/// `auth_token` is sent as a bearer token; a local server without auth
/// ignores it.
pub async fn connect_libsql(
    url: &str,
    auth_token: Option<&str>,
) -> Result<std::sync::Arc<libsql::Database>, BoxError> {
    // The fork's defaults: 16 requests in flight, 10 s to wait for a turn,
    // idle TCP connections kept 20 s.
    let db = libsql::Builder::new_remote(url.to_owned(), auth_token.unwrap_or("").to_owned())
        .build()
        .await?;
    super::libsql_migrate::run(&db, super::libsql_migrate::embedded()).await?;
    Ok(std::sync::Arc::new(db))
}
// db:libsql:end

impl Db {
    /// Report this pool's connections on `/metrics`.
    #[cfg(feature = "telemetry")]
    pub fn observe(&self, telemetry: &crate::telemetry::Telemetry) {
        match self {
            // db:sqlite:begin
            Self::Sqlite(pool) => {
                let (p, q) = (pool.clone(), pool.clone());
                telemetry.observe_pool(move || p.size(), move || q.num_idle());
            }
            // db:sqlite:end
            // db:postgres:begin
            Self::Postgres(pool) => {
                let (p, q) = (pool.clone(), pool.clone());
                telemetry.observe_pool(move || p.size(), move || q.num_idle());
            }
            // db:postgres:end
            // db:libsql:begin
            // Requests in flight, as a pool of `max_concurrent_requests` slots
            // (no limit: as many slots as requests in flight).
            Self::Libsql(db) => {
                fn slots(db: &libsql::Database) -> (usize, usize) {
                    db.stats().map_or((0, 0), |s| {
                        let size = s.max_concurrent_requests.unwrap_or(s.in_flight);
                        (size, size.saturating_sub(s.in_flight))
                    })
                }
                let (p, q) = (db.clone(), db.clone());
                telemetry.observe_pool(
                    move || u32::try_from(slots(&p).0).unwrap_or(u32::MAX),
                    move || slots(&q).1,
                );
            } // db:libsql:end
        }
    }

    /// Close the pool on shutdown (lets SQLite checkpoint its WAL into the
    /// main file). libSQL over HTTP holds nothing that needs closing.
    // Async for the pools; a libSQL-only build has nothing to await.
    #[allow(clippy::unused_async, clippy::unused_async_trait_impl)]
    pub async fn close(self) {
        match self {
            // db:sqlite:begin
            Self::Sqlite(pool) => pool.close().await,
            // db:sqlite:end
            // db:postgres:begin
            Self::Postgres(pool) => pool.close().await,
            // db:postgres:end
            // db:libsql:begin
            Self::Libsql(_) => {} // db:libsql:end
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
            // db:sqlite:begin
            Db::Sqlite(pool) => sqlx::query("SELECT 1").execute(pool).await.map(|_| ())?,
            // db:sqlite:end
            // db:postgres:begin
            Db::Postgres(pool) => sqlx::query("SELECT 1").execute(pool).await.map(|_| ())?,
            // db:postgres:end
            // db:libsql:begin
            Db::Libsql(db) => db.connect()?.query("SELECT 1", ()).await.map(|_| ())?,
            // db:libsql:end
        }
        Ok(())
    }
}
