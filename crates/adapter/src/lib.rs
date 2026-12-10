//! Adapters: everything that talks to the outside world on the way OUT.
//! Each repository has one implementation per backend, in the backend's
//! folder (`sqlite/note.rs`...). They share a trait (domain or app) and a
//! contract test suite (`tests/it`), never SQL.
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `scripts/prune.sh` deletes the backends a project does
//! not keep (and every file or folder named after them).
// kind:site:begin
pub mod contact; // where contact-form messages go
// kind:site:end
pub mod crypto; // password hashing, token signing, randomness
// db:libsql:begin
pub mod libsql;
// db:libsql:end
pub mod memory;
// db:postgres:begin
pub mod postgres;
// db:postgres:end
// db:sqlite:begin
pub mod sqlite;
// db:sqlite:end
