//! Adapters: everything that talks to the outside world on the way OUT.
//!
//! Grouped by entity or third-party capability, never by backend: a folder
//! when there are several implementations (`note/`, `mailer/`...), a single
//! file when there is one (`token_signer_ed25519.rs`). File names say everything
//! an editor tab needs, `<entity>_<tech>_<role>.rs`, and the folder module
//! re-exports the types (`adapter::note::NoteSqliteRepository`).
//! Implementations of one trait share a contract test suite (`tests/it`),
//! never SQL.
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `script/prune.sh` deletes the backends a project does not
//! keep, and every file named `*_<backend>_*.rs`.
pub mod activity; // activities + sign-ups: repository + read model per backend
pub mod file; // file records: repository + read model per backend
pub mod identity; // users + refresh tokens: one store per backend
pub mod mailer; // outbound email: memory, log, SMTP
pub mod note; // notes: repository + read model per backend
pub mod organization; // organizations + memberships: repository + read model per backend
pub mod password_hasher_argon2; // Argon2id
pub mod random_bytes_os; // the OS CSPRNG
pub mod storage; // file bytes: memory, local folder, S3
pub mod token_signer_ed25519; // Ed25519 JWT access tokens
