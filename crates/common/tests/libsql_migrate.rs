//! The libSQL migration runner (`common::libsql_migrate`).
//!
//! Cases that need a server run only when `LIBSQL_TEST_URL` is set (plus
//! `LIBSQL_TEST_AUTH_TOKEN` for a server that wants one). They share that
//! database with every other test, so each keeps its history in its own
//! bookkeeping table and creates tables with unique names.
use std::sync::Arc;

use common::libsql_migrate::{self, MigrateError, Migration};
use uuid::Uuid;

async fn server() -> Option<libsql::Database> {
    let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
        eprintln!("LIBSQL_TEST_URL not set: skipping libSQL test");
        return None;
    };
    let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").unwrap_or_default();
    let db = libsql::Builder::new_remote(url, token)
        .build()
        .await
        .unwrap();
    // Tables of runs that stopped before cleaning up (a failed assert).
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    drop_test_tables(&db, |id| created_at(id) < hour_ago).await;
    Some(db)
}

/// A unique bookkeeping table and table-name suffix for one test.
fn scope() -> (String, String) {
    let id = Uuid::now_v7().simple().to_string();
    (format!("_test_migrations_{id}"), id)
}

/// The id of a table a runner test made (`_test_migrations_<id>`, `t_<id>`,
/// `u_<id>`, `t1_<id>`...), or None for any other table.
fn test_table_id(name: &str) -> Option<&str> {
    let (prefix, id) = name.rsplit_once('_')?;
    let ours = matches!(prefix, "_test_migrations" | "t" | "u")
        || (prefix.len() == 2 && prefix.starts_with('t') && prefix.as_bytes()[1].is_ascii_digit());
    (ours && Uuid::try_parse(id).is_ok()).then_some(id)
}

/// When the test that owns `id` (a v7 uuid) started.
fn created_at(id: &str) -> std::time::SystemTime {
    let (secs, nanos) = Uuid::try_parse(id)
        .ok()
        .and_then(|u| u.get_timestamp())
        .map_or((0, 0), |t| t.to_unix());
    std::time::UNIX_EPOCH + std::time::Duration::new(secs, nanos)
}

/// Drops the runner-test tables whose id `pick` accepts. The test database
/// is shared, so tests leave behind only rows with unique ids, never tables.
async fn drop_test_tables(db: &libsql::Database, pick: impl Fn(&str) -> bool) {
    let conn = db.connect().unwrap();
    let mut rows = conn
        .query("SELECT name FROM sqlite_master WHERE type = 'table'", ())
        .await
        .unwrap();
    let mut names = Vec::new();
    while let Some(row) = rows.next().await.unwrap() {
        let name: String = row.get(0).unwrap();
        if test_table_id(&name).is_some_and(&pick) {
            names.push(name);
        }
    }
    for name in names {
        // Another test may be dropping the same table.
        let _ = conn
            .execute(&format!("DROP TABLE IF EXISTS \"{name}\""), ())
            .await;
    }
}

/// Drops the tables of one test, at its end.
async fn cleanup(db: &libsql::Database, id: &str) {
    drop_test_tables(db, |found| found == id).await;
}

/// `sql` is leaked: migrations are `&'static` because they are embedded.
fn migration(version: i64, sql: String) -> Migration {
    Migration {
        version,
        description: "test",
        sql: Box::leak(sql.into_boxed_str()),
    }
}

async fn count(db: &libsql::Database, sql: &str) -> i64 {
    let conn = db.connect().unwrap();
    let mut rows = conn.query(sql, ()).await.unwrap();
    rows.next().await.unwrap().unwrap().get(0).unwrap()
}

async fn table_exists(db: &libsql::Database, name: &str) -> bool {
    count(
        db,
        &format!("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = '{name}'"),
    )
    .await
        == 1
}

// db:sqlite:begin
#[test]
fn embedded_migrations_match_what_sqlx_applies_to_sqlite() {
    // Same versions, descriptions and checksums as sqlx's SQLite migrator,
    // so a database can move between the `sqlite:` and libSQL backends.
    let sqlx_side = sqlx::migrate!("../../db/migration/sqlite");
    let ours = libsql_migrate::embedded();
    assert!(!ours.is_empty());
    assert_eq!(sqlx_side.iter().count(), ours.len());
    for (theirs, ours) in sqlx_side.iter().zip(ours) {
        assert_eq!(theirs.version, ours.version);
        assert_eq!(theirs.description, ours.description);
        assert_eq!(&*theirs.checksum, ours.checksum().as_slice());
    }
}

// db:sqlite:end

#[tokio::test]
async fn applies_in_order_once_and_records_each_version() {
    let Some(db) = server().await else { return };
    let (table, id) = scope();
    let migrations = [
        // Deliberately out of order: the runner sorts by version.
        migration(2, format!("ALTER TABLE t_{id} ADD COLUMN note TEXT;")),
        migration(
            1,
            format!(
                "CREATE TABLE t_{id} (a INTEGER) STRICT; -- a comment\nINSERT INTO t_{id} VALUES (1);"
            ),
        ),
    ];
    assert_eq!(
        libsql_migrate::run_in(&db, &migrations, &table)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        libsql_migrate::run_in(&db, &migrations, &table)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        count(
            &db,
            &format!("SELECT count(*) FROM t_{id} WHERE note IS NULL")
        )
        .await,
        1
    );

    let conn = db.connect().unwrap();
    let mut rows = conn
        .query(
            &format!("SELECT version, success, checksum FROM {table} ORDER BY version"),
            (),
        )
        .await
        .unwrap();
    for expected in [&migrations[1], &migrations[0]] {
        let row = rows.next().await.unwrap().unwrap();
        assert_eq!(row.get::<i64>(0).unwrap(), expected.version);
        assert!(row.get::<bool>(1).unwrap());
        assert_eq!(row.get::<Vec<u8>>(2).unwrap(), expected.checksum());
    }
    drop(rows);
    cleanup(&db, &id).await;
}

#[tokio::test]
async fn an_edited_applied_migration_fails_loudly() {
    let Some(db) = server().await else { return };
    let (table, id) = scope();
    let original = [migration(1, format!("CREATE TABLE t_{id} (a INTEGER);"))];
    libsql_migrate::run_in(&db, &original, &table)
        .await
        .unwrap();
    let edited = [migration(
        1,
        format!("CREATE TABLE t_{id} (a INTEGER, b TEXT);"),
    )];
    let err = libsql_migrate::run_in(&db, &edited, &table)
        .await
        .unwrap_err();
    assert!(matches!(err, MigrateError::Changed { version: 1 }), "{err}");
    cleanup(&db, &id).await;
}

#[tokio::test]
async fn an_older_build_runs_on_a_database_a_newer_one_migrated() {
    // The rollback: the previous image starts on today's database, and what
    // the newer version wrote is still there when it comes back.
    let Some(db) = server().await else { return };
    let (table, id) = scope();
    let both = [
        migration(1, format!("CREATE TABLE t_{id} (a INTEGER);")),
        migration(2, format!("CREATE TABLE u_{id} (a INTEGER);")),
    ];
    libsql_migrate::run_in(&db, &both, &table).await.unwrap();
    let conn = db.connect().unwrap();
    conn.execute(&format!("INSERT INTO u_{id} (a) VALUES (7)"), ())
        .await
        .unwrap();

    let ran = libsql_migrate::run_in(&db, &both[..1], &table)
        .await
        .unwrap();
    assert_eq!(ran, 0);
    let ran = libsql_migrate::run_in(&db, &both, &table).await.unwrap();
    assert_eq!(ran, 0);
    assert_eq!(count(&db, &format!("SELECT count(*) FROM u_{id}")).await, 1);

    // What the older build knows is still checked.
    let edited = [migration(
        1,
        format!("CREATE TABLE t_{id} (a INTEGER, b TEXT);"),
    )];
    let err = libsql_migrate::run_in(&db, &edited, &table)
        .await
        .unwrap_err();
    assert!(matches!(err, MigrateError::Changed { version: 1 }), "{err}");
    cleanup(&db, &id).await;
}

#[tokio::test]
async fn a_failing_migration_leaves_nothing_of_itself_behind() {
    let Some(db) = server().await else { return };
    let (table, id) = scope();
    let migrations = [
        migration(1, format!("CREATE TABLE t_{id} (a INTEGER);")),
        // The first statement succeeds, the second does not: the whole
        // file must roll back, and it must not be recorded.
        migration(
            2,
            format!("CREATE TABLE u_{id} (a INTEGER); INSERT INTO nowhere_{id} VALUES (1);"),
        ),
    ];
    let err = libsql_migrate::run_in(&db, &migrations, &table)
        .await
        .unwrap_err();
    assert!(
        matches!(err, MigrateError::Failed { version: 2, .. }),
        "{err}"
    );
    assert!(table_exists(&db, &format!("t_{id}")).await);
    assert!(!table_exists(&db, &format!("u_{id}")).await);
    assert_eq!(
        count(&db, &format!("SELECT count(*) FROM {table}")).await,
        1
    );

    // Fixed in a later build: it applies from where it stopped.
    let fixed = [
        migrations[0],
        migration(2, format!("CREATE TABLE u_{id} (a INTEGER);")),
    ];
    assert_eq!(
        libsql_migrate::run_in(&db, &fixed, &table).await.unwrap(),
        1
    );
    cleanup(&db, &id).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn runners_started_together_apply_each_file_once() {
    // Several replicas starting at the same moment.
    let Some(db) = server().await else { return };
    let db = Arc::new(db);
    let (table, id) = scope();
    let migrations: Arc<Vec<Migration>> = Arc::new(
        (1..=3)
            .map(|v| migration(v, format!("CREATE TABLE t{v}_{id} (a INTEGER);")))
            .collect(),
    );
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..6 {
        let (db, migrations, table) = (db.clone(), migrations.clone(), table.clone());
        tasks.spawn(async move { libsql_migrate::run_in(&db, &migrations, &table).await });
    }
    let applied: usize = tasks.join_all().await.into_iter().map(|r| r.unwrap()).sum();
    assert_eq!(applied, 3);
    cleanup(&db, &id).await;
}
