//! The in-memory adapters: for domain-first development and as the fakes
//! of component tests, kept honest by the same contract suites as the SQL
//! ones (tests/it).
mod note;

pub use note::MemoryNotes;
