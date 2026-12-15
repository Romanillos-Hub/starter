//! `Note` of `api/openapi/note.yaml`, written by hand to match it (the hub
//! has not adopted a server code generator; see the hub-backend skill,
//! references/openapi.md). Field names follow the spec (camelCase). Wire
//! types hold primitives and ids and derive serde; they go no further inward than
//! the port. Shared by every operation that answers with a note.
use app::io::NoteView;
use domain::{UserId, note::NoteId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// `Note`.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NoteResponse {
    pub id: NoteId,
    pub title: String,
    pub body: String,
    pub owner_id: UserId,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// Read model -> wire type, field by field: the API and the read model can
/// then change independently.
impl From<NoteView> for NoteResponse {
    fn from(note: NoteView) -> Self {
        Self {
            id: note.id,
            title: note.title,
            body: note.body,
            owner_id: note.owner_id,
            created_at: note.created_at,
            updated_at: note.updated_at,
        }
    }
}
