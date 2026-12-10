//! Adapters: everything that talks to the outside world on the way OUT.
//! Each repository has one implementation per backend. They share a trait
//! and a contract test suite (`tests/repository_contract.rs`), never SQL.
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `scripts/prune.sh` deletes the backends a project does
//! not keep.
// db:libsql:begin
pub mod libsql;
// db:libsql:end
pub mod memory;
// db:postgres:begin
pub mod postgres;
// db:postgres:end
// db:sqlite:begin
pub mod sqlite;
// db:sqlite:end

use common::messaging::{Envelope, current_correlation_id};

use crate::domain::NoteEvent;

fn to_envelopes(events: &[NoteEvent]) -> Vec<Envelope> {
    let correlation_id = current_correlation_id();
    events
        .iter()
        .map(|e| Envelope::new(e.name(), e.payload(), correlation_id.clone()))
        .collect()
}

pub use common::clock::{SystemClock, truncate_to_micros};
