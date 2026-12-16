//! Where activities and sign-ups are kept: `ActivityRepository` (domain) and
//! `ActivityReadModel` (app), one implementation per backend.
mod activity_memory_repository;
// db:libsql:begin
mod activity_libsql_repository;
// db:libsql:end
// db:postgres:begin
mod activity_postgres_repository;
// db:postgres:end
// db:sqlite:begin
mod activity_sqlite_repository;
// db:sqlite:end

pub use activity_memory_repository::ActivityMemoryRepository;
// db:libsql:begin
pub use activity_libsql_repository::ActivityLibsqlRepository;
// db:libsql:end
// db:postgres:begin
pub use activity_postgres_repository::ActivityPostgresRepository;
// db:postgres:end
// db:sqlite:begin
pub use activity_sqlite_repository::ActivitySqliteRepository;
// db:sqlite:end
