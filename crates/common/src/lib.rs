//! What every layer shares; no business concept lives here. Pure by
//! default; each piece of infrastructure is behind a cargo feature (see
//! Cargo.toml), so the domain and app crates depend on this crate without
//! compiling a web framework or a database driver.
#![allow(clippy::needless_pass_by_value)]
pub mod auth; // Actor, Role, UserId; with `http`, the bearer-JWT extractor
pub mod clock; // where "now" comes from, so tests can control it
pub mod config; // reading environment variables into typed values
pub mod content; // what uploaded bytes are (sniffing), for any layer
pub mod error; // ErrorKind and the slug contract; with `http`, ApiError
pub mod health; // dependency checks; with `http`, /health and /healthz
pub mod messaging; // event envelope, handler contract, retry, in-process bus
pub mod paginate; // page requests, pages of results and the cursor between them
pub mod prefixed_id; // `note_<shortuuid>`: the id type every stored entity declares

#[cfg(feature = "db")]
pub mod db; // a pool per backend: SQLite pragmas, migrations applied
#[cfg(feature = "http")]
pub mod file;
#[cfg(feature = "http")]
pub mod jsonapi; // JSON:API documents: what every `/api` route reads and answers // uploads, content sniffing, signed links, safe file responses
// db:libsql:begin
#[cfg(feature = "db")]
pub mod libsql_migrate; // db/migration/sqlite applied over HTTP to libSQL
// db:libsql:end
#[cfg(feature = "outbox")]
pub mod outbox; // durable, broker-free event delivery from the outbox table
#[cfg(feature = "http")]
pub mod rate_limit; // per-client request limiting for any router
#[cfg(feature = "telemetry")]
pub mod telemetry; // logs, traces, metrics, /metrics
#[cfg(feature = "http")]
pub mod web; // embedded frontend (cache, CSP, SPA fallback), correlation id
