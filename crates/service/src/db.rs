//! The database: the hub rule for choosing a backend.
//!   `DATABASE_URL=postgres://`...          -> Postgres
//!   `DATABASE_URL=sqlite:`...              -> that SQLite file
//!   `DATABASE_URL=libsql://`... / https:// -> libSQL over HTTP (Bunny Database),
//!                                           token in `DATABASE_AUTH_TOKEN`
//!   unset                                -> create ./data/<service>.db and log where it is
//!
//! Opening each backend and applying its migrations is `common::db`'s job
//! (the adapter contract suites need it too); this module picks one, puts
//! it on `/metrics` and `/health`, and closes it on shutdown.
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: the template's `script/prune.sh` deletes the backends a
//! project does not keep. Keep the markers when editing.
use common::{db, messaging::BoxError};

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
    /// `DATABASE_HTTP2`: offer HTTP/2 to the libSQL server.
    pub http2: bool,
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
            http2: true,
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

    #[must_use]
    pub fn with_http2(mut self, http2: bool) -> Self {
        self.http2 = http2;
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
        let pool = db::connect_postgres(url).await?;
        tracing::info!(backend = "postgres", "database ready");
        return Ok(Db::Postgres(pool));
    }
    // db:postgres:end
    // db:sqlite:begin
    if url.starts_with("sqlite:") {
        let options = <sqlx::sqlite::SqliteConnectOptions as std::str::FromStr>::from_str(url)?;
        let pool = db::connect_sqlite(options).await?;
        tracing::info!(backend = "sqlite", url, "database ready");
        return Ok(Db::Sqlite(pool));
    }
    // db:sqlite:end
    // db:libsql:begin
    if ["libsql://", "https://", "http://"]
        .iter()
        .any(|p| url.starts_with(p))
    {
        let db = db::connect_libsql(url, config.auth_token.as_deref(), config.http2).await?;
        // Neither the URL nor the token is logged.
        tracing::info!(
            backend = "libsql",
            http_version = http_version(&db),
            "database ready"
        );
        return Ok(Db::Libsql(db));
    }
    // db:libsql:end
    Err(format!("DATABASE_URL must start with {}", SCHEMES.join(", ")).into())
}

// db:libsql:begin
/// The HTTP version the server negotiated: 2, or 1 for HTTP/1.1 (what the
/// client speaks when it was not told to offer HTTP/2, so it reports none).
fn http_version(db: &libsql::Database) -> u64 {
    if db.stats().and_then(|s| s.http2) == Some(true) {
        2
    } else {
        1
    }
}
// db:libsql:end

// db:sqlite:begin
async fn connect_default_sqlite(file: &std::path::Path) -> Result<Db, BoxError> {
    let pool = db::connect_sqlite_file(file).await?;
    tracing::warn!(
        backend = "sqlite", file = %file.display(),
        "DATABASE_URL is not set; using a local SQLite file"
    );
    Ok(Db::Sqlite(pool))
}
// db:sqlite:end

impl Db {
    /// Report this pool's connections on `/metrics`.
    pub fn observe(&self, telemetry: &common::telemetry::Telemetry) {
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
                let db = db.clone();
                let _ = telemetry
                    .meter()
                    .u64_observable_gauge("hub.db.http.version")
                    .with_description("HTTP version spoken to the database: 2, or 1 for HTTP/1.1")
                    .with_callback(move |observer| observer.observe(http_version(&db), &[]))
                    .build();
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
impl common::health::HealthCheck for DbHealth {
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

// db:libsql:begin
#[cfg(test)]
mod tests {
    use common::telemetry::{TelemetryConfig, init};

    use super::*;

    /// A local libsql-server has no TLS, so no HTTP/2 to negotiate: the
    /// metric says so even with the setting on.
    #[tokio::test]
    async fn metrics_name_the_http_version_spoken_to_libsql() {
        let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
            eprintln!("LIBSQL_TEST_URL not set: skipping libSQL test");
            return;
        };
        let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").ok();
        let expected = if url.starts_with("http://") { "1" } else { "2" };
        let config = DbConfig::new(Some(&url)).with_auth_token(token.as_deref());
        let db = connect(&config).await.unwrap();
        let telemetry = init(&TelemetryConfig::from_lookup("starter", |_| None)).unwrap();
        db.observe(&telemetry);
        let metrics = telemetry.render_metrics();
        let line = metrics
            .lines()
            .find(|l| l.starts_with("hub_db_http_version"))
            .expect("the gauge is there");
        assert_eq!(line.rsplit(' ').next(), Some(expected), "{line}");
    }
}
// db:libsql:end
