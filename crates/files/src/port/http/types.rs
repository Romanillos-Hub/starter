//! Wire types of `api/openapi/files.yaml`, written by hand to match it
//! (the hub has not adopted a server code generator). Field names follow
//! the spec (camelCase). Wire types hold primitives and derive serde; they
//! are converted to and from domain types in the handlers.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// `File`.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileResponse {
    pub id: Uuid,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub previewable: bool,
    pub owner_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub uploaded_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// `FileLinks`.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileLinksResponse {
    pub download: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// The one error shape of every hub API.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ErrorBody {
    /// Stable identifier; the frontend translates this.
    pub slug: String,
    /// English text for developers; never shown to users, never parsed.
    pub message: String,
    /// Values for the frontend to interpolate (`{"max": 10485760}`). Absent
    /// when there are none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, serde_json::Value>,
}
