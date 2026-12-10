//! Wire types of `api/openapi/notes.yaml`, written by hand to match it
//! (the hub has not adopted a server code generator; see the hub-backend
//! skill, references/openapi.md). Field names follow the spec (camelCase).
//!
//! Wire types hold primitives and derive serde. They are converted to and
//! from domain types in the handlers and go no further inward than this
//! module.
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// `WriteNote`. Lengths are NOT checked here: `Title::new` and `Body::new`
/// are the one place that knows the rules.
#[derive(Debug, Deserialize)]
pub struct WriteNoteBody {
    pub id: Uuid,
    pub title: String,
    pub body: String,
}

/// `EditNote`.
#[derive(Debug, Deserialize)]
pub struct EditNoteBody {
    pub title: String,
    pub body: String,
}

/// `Note`.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NoteResponse {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub owner_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}
