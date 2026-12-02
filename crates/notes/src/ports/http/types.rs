//! Wire types of `api/openapi/notes.yaml`, written by hand to match it
//! (the hub has not adopted a server code generator; see the hub-backend
//! skill, references/openapi.md). Field names follow the spec (camelCase).
//!
//! Wire types hold primitives and derive serde. They are converted to and
//! from domain types in the handlers and go no further inward than this
//! module.
use std::collections::BTreeMap;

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

/// The one error shape of every hub API.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ErrorBody {
    /// Stable identifier; the frontend translates this.
    pub slug: String,
    /// English text for developers; never shown to users, never parsed.
    pub message: String,
    /// Values for the frontend to interpolate (`{"max": 120}`). Absent when
    /// there are none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, serde_json::Value>,
}
