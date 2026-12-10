//! Postgres adapters (sqlx).
mod file;
mod identity;
mod note;

pub use file::PgFiles;
pub use identity::PgIdentityStore;
pub use note::PgNotes;
