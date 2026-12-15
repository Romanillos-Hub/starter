//! `File` of `api/openapi/file.yaml`, written by hand to match it (the hub
//! has not adopted a server code generator). Field names follow the spec
//! (camelCase). Shared by every operation that answers with a file.
use app::io::FileView;
use common::file;
use domain::{UserId, file::FileId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// `File`.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileResponse {
    pub id: FileId,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub previewable: bool,
    pub owner_id: UserId,
    #[serde(with = "time::serde::rfc3339")]
    pub uploaded_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// Read model -> wire type, field by field.
impl From<FileView> for FileResponse {
    fn from(file: FileView) -> Self {
        Self {
            id: file.id,
            previewable: file::can_show_inline(&file.content_type),
            name: file.name,
            content_type: file.content_type,
            size: file.size,
            owner_id: file.owner_id,
            uploaded_at: file.uploaded_at,
            updated_at: file.updated_at,
        }
    }
}
