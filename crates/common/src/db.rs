//! Opening a database with its migrations applied, one function per
//! backend: the service's `db::connect` picks one from `DATABASE_URL`, and
//! the adapter contract suites open test databases with the same code. The
//! migrations are `db/migration/{sqlite,postgres}` at the root of the
//! project, embedded at compile time (`sqlx::migrate!`; for libSQL,
//! `libsql_build.rs` and `crate::libsql_migrate`).
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: the template's `script/prune.sh` deletes the backends a
//! project does not keep. Keep the markers when editing.
use crate::messaging::BoxError;

// db:sqlite,postgres:begin
/// The embedded migrations, ready to run on a database that a newer version
/// of the service already migrated further: a rollback runs the previous
/// image on today's database (hub-devops, shipping). Versions this build
/// does not know are skipped; a known one that changed or failed still
/// stops the start.
macro_rules! migrator {
    ($dir:literal) => {{
        let mut migrator = sqlx::migrate!($dir);
        migrator.set_ignore_missing(true);
        migrator
    }};
}
// db:sqlite,postgres:end

// db:postgres:begin
/// A Postgres pool with the migrations applied.
pub async fn connect_postgres(url: &str) -> Result<sqlx::PgPool, BoxError> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(url)
        .await?;
    migrator!("../../db/migration/postgres").run(&pool).await?;
    Ok(pool)
}
// db:postgres:end

// db:sqlite:begin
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
    migrator!("../../db/migration/sqlite").run(&pool).await?;
    Ok(pool)
}
// db:sqlite:end

// db:libsql:begin
/// libSQL over HTTP (`libsql://`, `https://`, or `http://` for a local
/// libsql-server), with the SQLite migrations applied by the libSQL runner.
/// `auth_token` is sent as a bearer token; a local server without auth
/// ignores it.
///
/// `http2`: offer HTTP/2 in the TLS handshake and use what the server picks
/// (`Database::stats().http2`). Without TLS there is nothing to negotiate, so
/// an `http://` server is always spoken to over HTTP/1.1.
pub async fn connect_libsql(
    url: &str,
    auth_token: Option<&str>,
    http2: bool,
) -> Result<std::sync::Arc<libsql::Database>, BoxError> {
    // The fork's defaults: 16 requests in flight, 10 s to wait for a turn,
    // idle TCP connections kept 20 s.
    let db = libsql::Builder::new_remote(url.to_owned(), auth_token.unwrap_or("").to_owned())
        .http2(http2)
        .build()
        .await?;
    super::libsql_migrate::run(&db, super::libsql_migrate::embedded()).await?;
    Ok(std::sync::Arc::new(db))
}
// db:libsql:end
