use domain::{UserId, note::NoteId};
use time::OffsetDateTime;

/// A note as the queries return it.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteView {
    pub id: NoteId,
    pub owner_id: UserId,
    pub title: String,
    pub body: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}
