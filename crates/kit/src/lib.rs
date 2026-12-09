//! The hub kit, copied from the hub-backend skill (`assets/reference/src`).
//! Infrastructure every context shares; no business concepts live here.
//!
//! Keep the module files identical to the skill's (only the migrations paths
//! in `db.rs` and `libsql_build.rs` differ): fix things there first, then copy. The one pedantic
//! lint allowed below would need public signature changes in the skill.
#![allow(clippy::needless_pass_by_value)]
pub mod db; // DATABASE_URL rule, SQLite pragmas, migrations, DbHealth
pub mod email; // outbound email port + SMTP / log / memory mailers
pub mod files; // uploads, content sniffing, signed links, safe file responses
pub mod health; // /health and /healthz
// db:libsql:begin
pub mod libsql_migrate; // migrations/sqlite applied over HTTP to libSQL
pub mod libsql_pool; // libSQL connections opened once and shared
// db:libsql:end
pub mod messaging; // event envelope, handler contract, retry, in-process bus
pub mod outbox; // durable, broker-free event delivery from the outbox table
pub mod rate_limit; // per-client request limiting for any router
pub mod storage; // file storage port + S3-compatible / local / memory
pub mod telemetry; // logs, traces, metrics, /metrics
pub mod web; // serves the embedded frontend: cache, CSP, SPA fallback
