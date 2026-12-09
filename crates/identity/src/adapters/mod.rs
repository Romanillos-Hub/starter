//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: the template's `scripts/prune.sh` deletes the backends a
//! project does not keep.
pub mod crypto;
// db:libsql:begin
pub mod libsql;
pub mod libsql_migrate;
pub mod libsql_pool;
// db:libsql:end
pub mod memory;
// db:postgres:begin
pub mod postgres;
// db:postgres:end
// db:sqlite:begin
pub mod sqlite;
// db:sqlite:end
