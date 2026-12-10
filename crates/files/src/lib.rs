//! Files: the starter's example of files people upload.
//!
//! The database holds the facts (name, type, size, owner, which stored
//! object holds the bytes); storage holds only the bytes, under keys this
//! context makes up. Layers as in `notes`: a module may only `use` modules
//! listed above it, and `port` and `adapter` never see each other.
pub mod adapter; // OUTPUTS: repositories and read models (memory + one per database)
pub mod app; // use cases: one command or query per file
pub mod domain; // business rules; no I/O, no sqlx/axum/tokio
pub mod port; // INPUTS: HTTP (api/openapi/files.yaml), event handlers
