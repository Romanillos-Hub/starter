//! Queries return data and change nothing. They return dedicated read types
//! with public fields (not domain entities, not `OpenAPI` types) from a
//! read-model trait declared here, by its consumer, and implemented by an
//! adapter with whatever SQL is fastest.
mod note_by_id;
mod visible_notes;

pub use note_by_id::{NoteById, NoteByIdHandler};
pub use visible_notes::{VisibleNotes, VisibleNotesHandler};

use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::{Actor, NoteError, NoteId};

#[derive(Debug, Clone, PartialEq)]
pub struct NoteView {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub title: String,
    pub body: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[async_trait::async_trait]
pub trait NotesReadModel: Send + Sync {
    /// The notes `actor` may see, most recently updated first (ties: newest
    /// id first). Authorization for collections is a filter in the query
    /// itself: own notes, or every note for an admin.
    async fn visible_to(&self, actor: &Actor) -> Result<Vec<NoteView>, NoteError>;

    /// `NotFound` if missing or not visible to `actor` (checked with the
    /// domain's `may_access` after loading).
    async fn by_id(&self, id: NoteId, actor: &Actor) -> Result<NoteView, NoteError>;
}
