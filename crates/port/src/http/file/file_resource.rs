//! `FileResource` of `api/openapi/file.yaml`, written by hand to match it
//! (the hub has not adopted a server code generator). Field names follow the
//! spec (camelCase). Shared by every operation that answers with a file.
use app::io::FileView;
use common::{
    file,
    jsonapi::{Resource, ResourceType, ToOne},
};
use serde::Serialize;
use time::OffsetDateTime;

use crate::http::identity::USERS;

/// Uploads are multipart, so no request carries this document: there is no
/// member to refuse.
const FILES: ResourceType = ResourceType {
    name: "files",
    read_only: &[],
};

pub(super) type FileResource = Resource<FileAttributes, FileRelationships>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FileAttributes {
    name: String,
    content_type: String,
    size: u64,
    previewable: bool,
    #[serde(with = "time::serde::rfc3339")]
    uploaded_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub(super) struct FileRelationships {
    owner: ToOne,
}

/// Read model -> wire type, field by field.
pub(super) fn file_resource(file: FileView) -> FileResource {
    let attributes = FileAttributes {
        previewable: file::can_show_inline(&file.content_type),
        name: file.name,
        content_type: file.content_type,
        size: file.size,
        uploaded_at: file.uploaded_at,
        updated_at: file.updated_at,
    };
    Resource::new(&FILES, file.id, attributes).with_relationships(FileRelationships {
        owner: ToOne::new(&USERS, file.owner_id),
    })
}
