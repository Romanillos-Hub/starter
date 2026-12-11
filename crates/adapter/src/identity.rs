//! Users and their refresh tokens: the example of ONE adapter for several
//! tightly tied entities. `UserStore` and `RefreshStore` are separate domain
//! traits, but a refresh token belongs to a user (foreign key, cascade
//! delete) and the identity rules change both together, so each backend has
//! one store that implements both over one pool, where a write touching
//! both is one transaction. A repository per entity could not share it.
//! Such an adapter is named after the context (`identity_*_store`), not an
//! entity. All of them are held to `tests/it/identity.rs`.
mod identity_memory_store;
// db:libsql:begin
mod identity_libsql_store;
// db:libsql:end
// db:postgres:begin
mod identity_postgres_store;
// db:postgres:end
// db:sqlite:begin
mod identity_sqlite_store;
// db:sqlite:end

pub use identity_memory_store::IdentityMemoryStore;
// db:libsql:begin
pub use identity_libsql_store::IdentityLibsqlStore;
// db:libsql:end
// db:postgres:begin
pub use identity_postgres_store::IdentityPostgresStore;
// db:postgres:end
// db:sqlite:begin
pub use identity_sqlite_store::IdentitySqliteStore;
// db:sqlite:end
