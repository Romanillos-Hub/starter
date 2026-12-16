use domain::{
    UserId,
    note::{Note, NoteId},
};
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

/// A note a command has just saved, as a query would return it.
impl From<&Note> for NoteView {
    fn from(note: &Note) -> Self {
        Self {
            id: note.id(),
            owner_id: note.owner(),
            title: note.title().as_str().to_owned(),
            body: note.body().as_str().to_owned(),
            created_at: note.created_at(),
            updated_at: note.updated_at(),
        }
    }
}
