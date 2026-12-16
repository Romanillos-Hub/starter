//! Where organizations and memberships are kept: `OrganizationRepository`
//! (domain) and `OrganizationReadModel` (app), one implementation per backend.
mod organization_memory_repository;
// db:libsql:begin
mod organization_libsql_repository;
// db:libsql:end
// db:postgres:begin
mod organization_postgres_repository;
// db:postgres:end
// db:sqlite:begin
mod organization_sqlite_repository;
// db:sqlite:end

pub use organization_memory_repository::OrganizationMemoryRepository;
// db:libsql:begin
pub use organization_libsql_repository::OrganizationLibsqlRepository;
// db:libsql:end
// db:postgres:begin
pub use organization_postgres_repository::OrganizationPostgresRepository;
// db:postgres:end
// db:sqlite:begin
pub use organization_sqlite_repository::OrganizationSqliteRepository;
// db:sqlite:end
