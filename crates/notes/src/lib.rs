//! Notes: the starter's example bounded context.
//!
//! Layers, innermost first. A module may only `use` modules listed above
//! it, and `ports` and `adapters` never see each other (enforced by
//! `scripts/check-layers.sh`).
pub mod adapters; // OUTPUTS: repositories and read models (memory + one per database)
pub mod app; // use cases: one command or query per file
pub mod domain; // business rules; no I/O, no sqlx/axum/tokio
pub mod ports; // INPUTS: HTTP (api/openapi/notes.yaml), event handlers
