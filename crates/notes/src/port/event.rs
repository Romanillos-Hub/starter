//! Event port: handlers that react to events delivered by the outbox.
//!
//! The starter has one, deliberately trivial, so the whole path (aggregate
//! -> outbox row in the same transaction -> dispatcher -> handler) runs from
//! the first day and a new context has a working example to copy. Replace
//! it with a real policy ("when a note is written, notify...") or delete it.
use common::messaging::{Envelope, EventHandler, HandlerError};
use serde::Deserialize;
use uuid::Uuid;

use crate::domain::NoteEvent;

/// Writes one `info` line per note event: the audit trail an operator
/// greps by correlation id. Idempotent in the only way a log can be: a
/// redelivered event logs the same line again, which is harmless.
pub struct LogNoteActivity;

/// The handler's OWN view of the payload, with only the fields it reads.
/// A handler in another context would do the same instead of importing
/// this context's event types.
#[derive(Deserialize)]
struct Activity {
    note_id: Uuid,
}

#[async_trait::async_trait]
impl EventHandler for LogNoteActivity {
    fn name(&self) -> &'static str {
        "notes.log_note_activity"
    }

    fn events(&self) -> &'static [&'static str] {
        &[NoteEvent::WRITTEN, NoteEvent::EDITED, NoteEvent::DELETED]
    }

    async fn handle(&self, envelope: &Envelope) -> Result<(), HandlerError> {
        let activity: Activity = envelope.decode()?;
        tracing::info!(
            event = %envelope.name,
            note_id = %activity.note_id,
            correlation_id = ?envelope.correlation_id,
            "note activity"
        );
        Ok(())
    }
}
