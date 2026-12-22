// db:sqlite,postgres:begin
//! A rollback runs the previous image on today's database: the sqlx
//! runners (`common::db`) start on a database that a newer build migrated
//! further, keep what it wrote, and still check what they know. The libSQL
//! runner has the same case in `libsql_migrate.rs`.
//!
//! A newer build is simulated by one more applied migration than the
//! embedded files: a table of its own and its row in `_sqlx_migrations`.

/// Far above any real version, so it never meets one.
const NEWER: i64 = 99_000_000_000_000;

/// The table a newer build made, and its row in sqlx's bookkeeping.
/// `checksum` is a one-byte blob literal in the backend's syntax.
fn newer_migration(checksum: &str) -> [sqlx::AssertSqlSafe<String>; 2] {
    [
        sqlx::AssertSqlSafe("CREATE TABLE future (a INTEGER)".to_owned()),
        sqlx::AssertSqlSafe(format!(
            "INSERT INTO _sqlx_migrations \
             (version, description, success, checksum, execution_time) \
             VALUES ({NEWER}, 'from a newer build', TRUE, {checksum}, 0)"
        )),
    ]
}
// db:sqlite,postgres:end

// db:sqlite:begin
#[tokio::test]
async fn sqlite_an_older_build_runs_on_a_database_a_newer_one_migrated() {
    let dir = std::env::temp_dir().join(format!("rollback-{}", uuid::Uuid::now_v7()));
    let file = dir.join("app.db");
    let pool = common::db::connect_sqlite_file(&file).await.unwrap();
    for statement in newer_migration("x'00'") {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    sqlx::query("INSERT INTO future (a) VALUES (7)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let pool = common::db::connect_sqlite_file(&file).await.unwrap();
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM future")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
    pool.close().await;
    let _ = std::fs::remove_dir_all(dir);
}
// db:sqlite:end

// db:postgres:begin
#[tokio::test]
async fn postgres_an_older_build_runs_on_a_database_a_newer_one_migrated() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        eprintln!("TEST_POSTGRES_URL not set: skipping Postgres rollback test");
        return;
    };
    // A schema of its own: the shared test database keeps its history.
    let schema = format!("rollback_{}", uuid::Uuid::now_v7().simple());
    let admin = sqlx::PgPool::connect(&url).await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let scoped = format!("{url}{separator}options=-c%20search_path%3D{schema}");

    let pool = common::db::connect_postgres(&scoped).await.unwrap();
    for statement in newer_migration("'\\x00'::bytea") {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    sqlx::query("INSERT INTO future (a) VALUES (7)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let pool = common::db::connect_postgres(&scoped).await.unwrap();
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM future")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&admin)
        .await
        .unwrap();
}
// db:postgres:end
