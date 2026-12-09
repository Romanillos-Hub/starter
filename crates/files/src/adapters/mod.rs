//! Adapters: everything that talks to the outside world on the way OUT.
//! Each repository has one implementation per backend. They share a trait
//! and a contract test suite (`tests/repository_contract.rs`), never SQL.
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `scripts/prune.sh` deletes the backends a project does
//! not keep. Storage is not here: it is the kit's `FileStorage`, chosen in
//! `main`.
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

use crate::{
    app::{Clock, query::FileView},
    domain::{FileEvent, StoredFile},
};

fn to_envelopes(events: &[FileEvent]) -> Vec<Envelope> {
    let correlation_id = current_correlation_id();
    events
        .iter()
        .map(|e| Envelope::new(e.name(), e.payload(), correlation_id.clone()))
        .collect()
}

fn view(file: &StoredFile) -> FileView {
    let c = file.content();
    FileView {
        id: file.id().as_uuid(),
        owner_id: file.owner().as_uuid(),
        name: c.name.as_str().to_owned(),
        content_type: c.content_type.as_str().to_owned(),
        size: c.size.get(),
        blob_id: c.blob.as_uuid(),
        uploaded_at: file.uploaded_at(),
        updated_at: file.updated_at(),
    }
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
