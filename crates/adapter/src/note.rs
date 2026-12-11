//! Where notes are kept: `NoteRepository` (domain) and `NoteReadModel`
//! (app), one implementation per backend. Memory is the fake of component
//! tests; all of them pass the same contract suite (`tests/it/note.rs`).
mod note_memory_repository;
// db:libsql:begin
mod note_libsql_repository;
// db:libsql:end
// db:postgres:begin
mod note_postgres_repository;
// db:postgres:end
// db:sqlite:begin
mod note_sqlite_repository;
// db:sqlite:end

pub use note_memory_repository::NoteMemoryRepository;
// db:libsql:begin
pub use note_libsql_repository::NoteLibsqlRepository;
// db:libsql:end
// db:postgres:begin
pub use note_postgres_repository::NotePostgresRepository;
// db:postgres:end
// db:sqlite:begin
pub use note_sqlite_repository::NoteSqliteRepository;
// db:sqlite:end
