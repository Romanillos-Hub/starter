//! Migration runner for libSQL over HTTP (Bunny Database, libsql-server).
//!
//! The `libsql` crate has no runner and sqlx cannot talk to libSQL over
//! HTTP, so this small one applies the SAME files as the SQLite backend
//! (`db/migration/sqlite/*.sql`, embedded at compile time by
//! `libsql_build.rs`). It keeps sqlx's bookkeeping on purpose: the same
//! `_sqlx_migrations` table, columns and SHA-384 checksums as sqlx's SQLite
//! migrator, so a database can move between the `sqlite:` file backend and
//! libSQL (export / import) without its history getting lost.
//!
//! Rules, the same as `sqlx::migrate!`:
//! - files run in version order, each in its own transaction, recorded in
//!   the same transaction as its statements;
//! - an applied file whose content changed is an error, as is one left
//!   marked as failed;
//! - a version applied in the database but unknown to this build is skipped,
//!   not an error (sqlx's `set_ignore_missing`): a newer version of the
//!   service migrated further, and this one is the rollback running on
//!   today's database (hub-devops, shipping);
//! - running it again, or from several replicas at once, is safe: the final check
//!   "is this version applied?" runs inside the write transaction
//!   (`BEGIN IMMEDIATE`), so only one runner applies each file.
//!
//! The file is identical in every crate that carries it; only the build
//! script's directory differs.
use std::time::Instant;

use libsql::TransactionBehavior;
use sha2::{Digest, Sha384};

/// One embedded `db/migration/sqlite/<version>_<description>.sql` file.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: i64,
    pub description: &'static str,
    pub sql: &'static str,
}

impl Migration {
    /// sqlx's checksum: SHA-384 of the file's exact bytes.
    pub fn checksum(&self) -> Vec<u8> {
        Sha384::digest(self.sql.as_bytes()).to_vec()
    }
}

/// The migrations embedded in this build, in version order.
pub fn embedded() -> &'static [Migration] {
    include!(concat!(env!("OUT_DIR"), "/libsql_migrations.rs"))
}

#[derive(Debug, thiserror::Error)]
pub enum MigrateError {
    #[error(
        "migration {version} was applied but its file has changed since; \
         never edit an applied migration, add a new one"
    )]
    Changed { version: i64 },
    #[error("migration {version} is recorded as failed; repair the database by hand")]
    Dirty { version: i64 },
    #[error("migration {version} failed: {source}")]
    Failed {
        version: i64,
        #[source]
        source: libsql::Error,
    },
    #[error("migrations: {0}")]
    Database(#[from] libsql::Error),
}

/// sqlx's bookkeeping table.
pub const TABLE: &str = "_sqlx_migrations";

const CREATE_TABLE: &str = "CREATE TABLE IF NOT EXISTS {table} (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    success BOOLEAN NOT NULL,
    checksum BLOB NOT NULL,
    execution_time BIGINT NOT NULL
)";

/// Apply every migration in `migrations` that the database does not have
/// yet. Returns how many were applied by this call.
pub async fn run(db: &libsql::Database, migrations: &[Migration]) -> Result<usize, MigrateError> {
    run_in(db, migrations, TABLE).await
}

/// `run` with another bookkeeping table: lets tests share one database
/// without sharing a history. `table` is a trusted identifier, not input.
pub async fn run_in(
    db: &libsql::Database,
    migrations: &[Migration],
    table: &str,
) -> Result<usize, MigrateError> {
    let conn = db.connect()?;
    conn.execute(&CREATE_TABLE.replace("{table}", table), ())
        .await?;

    let mut rows = conn
        .query(
            &format!("SELECT version, success, checksum FROM {table} ORDER BY version"),
            (),
        )
        .await?;
    // What is already applied needs no transaction: most starts have nothing
    // to do, and they must not queue for the write lock to find that out.
    let mut done = Vec::new();
    let mut newer = Vec::new();
    while let Some(row) = rows.next().await? {
        let version: i64 = row.get(0)?;
        let Some(migration) = migrations.iter().find(|m| m.version == version) else {
            newer.push(version);
            continue;
        };
        check_applied(migration, row.get(1)?, &row.get::<Vec<u8>>(2)?)?;
        done.push(version);
    }
    if !newer.is_empty() {
        tracing::warn!(
            ?newer,
            "the database has migrations this build does not know: a newer version \
             applied them, and this one runs on them (a rollback)"
        );
    }

    let mut sorted = migrations.to_vec();
    sorted.retain(|m| !done.contains(&m.version));
    sorted.sort_by_key(|m| m.version);
    let mut applied = 0;
    for migration in &sorted {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        match apply(&tx, migration, table).await {
            Ok(ran) => {
                tx.commit().await?;
                if ran {
                    tracing::info!(
                        version = migration.version,
                        description = migration.description,
                        "migration applied"
                    );
                    applied += 1;
                }
            }
            Err(e) => {
                // Explicit: dropping a remote transaction only rolls back
                // on a best-effort background task.
                let _ = tx.rollback().await;
                return Err(e);
            }
        }
    }
    Ok(applied)
}

/// A recorded migration finished, and its file has not changed since.
fn check_applied(
    migration: &Migration,
    success: bool,
    checksum: &[u8],
) -> Result<(), MigrateError> {
    let version = migration.version;
    if !success {
        Err(MigrateError::Dirty { version })
    } else if checksum != migration.checksum() {
        Err(MigrateError::Changed { version })
    } else {
        Ok(())
    }
}

/// `Ok(false)`: already applied with the same checksum.
async fn apply(
    tx: &libsql::Transaction,
    migration: &Migration,
    table: &str,
) -> Result<bool, MigrateError> {
    let version = migration.version;
    let mut rows = tx
        .query(
            &format!("SELECT success, checksum FROM {table} WHERE version = ?1"),
            [version],
        )
        .await?;
    if let Some(row) = rows.next().await? {
        check_applied(migration, row.get(0)?, &row.get::<Vec<u8>>(1)?)?;
        return Ok(false);
    }
    drop(rows);

    let started = Instant::now();
    tx.execute_batch(migration.sql)
        .await
        .map_err(|source| MigrateError::Failed { version, source })?;
    let elapsed = i64::try_from(started.elapsed().as_nanos()).unwrap_or(i64::MAX);
    tx.execute(
        &format!(
            "INSERT INTO {table} (version, description, success, checksum, execution_time)
             VALUES (?1, ?2, TRUE, ?3, ?4)"
        ),
        libsql::params![
            version,
            migration.description,
            migration.checksum(),
            elapsed
        ],
    )
    .await?;
    Ok(true)
}
