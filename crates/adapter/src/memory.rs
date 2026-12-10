//! The in-memory adapters: for domain-first development and as the fakes
//! of component tests, kept honest by the same contract suites as the SQL
//! ones (tests/it).
mod file;
mod note;

pub use file::MemoryFiles;
pub use note::MemoryNotes;
