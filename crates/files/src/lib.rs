//! Files: the starter's example of files people upload.
//!
//! The database holds the facts (name, type, size, owner, which stored
//! object holds the bytes); storage holds only the bytes, under keys this
//! context makes up. Layers as in `notes`: a module may only `use` modules
//! listed above it, and `ports` and `adapters` never see each other.
pub mod adapters; // OUTPUTS: repositories and read models (memory + one per database)
pub mod app; // use cases: one command or query per file
pub mod domain; // business rules; no I/O, no sqlx/axum/tokio
pub mod ports; // INPUTS: HTTP (api/openapi/files.yaml), event handlers
