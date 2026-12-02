//! Adapters: everything that talks to the outside world on the way OUT.
//! Each repository has one implementation per backend. They share a trait
//! and a contract test suite (`tests/repository_contract.rs`), never SQL.
pub mod memory;
pub mod postgres;
pub mod sqlite;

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
