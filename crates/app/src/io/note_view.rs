use time::OffsetDateTime;
use uuid::Uuid;

/// A note as the queries return it.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteView {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub title: String,
    pub body: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}
