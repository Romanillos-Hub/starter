//! Adapters: everything that talks to the outside world on the way OUT.
//! Each repository has one implementation per backend. They share a trait
//! and a contract test suite (`tests/repository_contract.rs`), never SQL.
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `scripts/prune-db.sh` deletes the backends a project does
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

use kit::messaging::{Envelope, current_correlation_id};
use time::OffsetDateTime;

use crate::{app::Clock, domain::NoteEvent};

fn to_envelopes(events: &[NoteEvent]) -> Vec<Envelope> {
    let correlation_id = current_correlation_id();
    events
        .iter()
        .map(|e| Envelope::new(e.name(), e.payload(), correlation_id.clone()))
        .collect()
}

/// The real clock, truncated to microseconds (what Postgres `timestamptz`
/// and the SQLite text format both keep).
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        truncate_to_micros(OffsetDateTime::now_utc())
    }
}

pub fn truncate_to_micros(t: OffsetDateTime) -> OffsetDateTime {
    t.replace_nanosecond(t.nanosecond() / 1_000 * 1_000)
        .expect("a smaller nanosecond value is always valid")
}
