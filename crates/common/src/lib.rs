//! What every layer shares; no business concept lives here. Pure by
//! default; each piece of infrastructure is behind a cargo feature (see
//! Cargo.toml), so the domain and app crates depend on this crate without
//! compiling a web framework or a database driver.
#![allow(clippy::needless_pass_by_value)]
pub mod auth; // Actor, Role, UserId; with `http`, the bearer-JWT extractor
pub mod clock; // where "now" comes from, so tests can control it
pub mod config; // reading environment variables into typed values
pub mod content; // what uploaded bytes are (sniffing), for any layer
pub mod decorator; // span + metrics around every command and query
pub mod error; // ErrorKind and the slug contract; with `http`, ApiError
pub mod health; // dependency checks; with `http`, /health and /healthz
pub mod messaging; // event envelope, handler contract, retry, in-process bus
pub mod paginate; // page requests and pages of results
pub mod storage; // file storage port; with `storage`, S3-compatible / local / memory

#[cfg(feature = "db")]
pub mod db; // DATABASE_URL rule, SQLite pragmas, migrations, DbHealth
#[cfg(feature = "email")]
pub mod email; // outbound email port + SMTP / log / memory mailers
#[cfg(feature = "http")]
pub mod files; // uploads, content sniffing, signed links, safe file responses
// db:libsql:begin
#[cfg(feature = "db")]
pub mod libsql_migrate; // migrations/sqlite applied over HTTP to libSQL
// db:libsql:end
#[cfg(feature = "outbox")]
pub mod outbox; // durable, broker-free event delivery from the outbox table
#[cfg(feature = "http")]
pub mod rate_limit; // per-client request limiting for any router
#[cfg(feature = "telemetry")]
pub mod telemetry; // logs, traces, metrics, /metrics
#[cfg(feature = "http")]
pub mod web; // embedded frontend (cache, CSP, SPA fallback), correlation id
