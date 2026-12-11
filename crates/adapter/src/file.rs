//! Where file records are kept (the bytes are in storage): `FileRepository`
//! (domain) and `FileReadModel` (app), one implementation per backend, all
//! held to `tests/it/file.rs`.
mod file_memory_repository;
// db:libsql:begin
mod file_libsql_repository;
// db:libsql:end
// db:postgres:begin
mod file_postgres_repository;
// db:postgres:end
// db:sqlite:begin
mod file_sqlite_repository;
// db:sqlite:end

pub use file_memory_repository::FileMemoryRepository;
// db:libsql:begin
pub use file_libsql_repository::FileLibsqlRepository;
// db:libsql:end
// db:postgres:begin
pub use file_postgres_repository::FilePostgresRepository;
// db:postgres:end
// db:sqlite:begin
pub use file_sqlite_repository::FileSqliteRepository;
// db:sqlite:end
