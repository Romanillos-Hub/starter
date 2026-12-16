//! `GET /files/{id}/links`: short-lived signed links to the bytes.
use app::query::GetFile;
use axum::{
    extract::{Path, State, rejection::PathRejection},
    http::header,
    response::{IntoResponse, Response},
};
use common::{
    auth::AuthActor,
    error::ApiError,
    file::{self, Disposition},
    jsonapi::{Document, Resource, ResourceType},
};
use domain::file::{FileError, FileId};
use serde::Serialize;
use time::OffsetDateTime;

use super::file_link_claims::FileLinkClaims;
use crate::http::HttpState;

/// The links of one file: the id is the file's.
const FILE_LINKS: ResourceType = ResourceType {
    name: "file-links",
    read_only: &[],
};

/// The attributes of `FileLinksResource`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileLinksAttributes {
    download: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    view: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}

/// Signs links only for someone who may see the file (the query checks).
pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<FileId>, PathRejection>,
) -> Result<Response, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let file = state
        .app
        .query
        .get_file
        .handle(GetFile { file_id: id, actor })
        .await?;
    let config = &state.file;
    let expires = (config.now)() + config.link_lifetime.as_secs();
    let link = |disposition| {
        let claims = FileLinkClaims {
            file: id,
            actor,
            disposition,
        };
        let token = config.links.sign(&claims.encode(), expires);
        format!("{}/files/{id}/content/{token}", config.base_path)
    };
    let attributes = FileLinksAttributes {
        download: link(Disposition::Attachment),
        view: file::can_show_inline(&file.content_type).then(|| link(Disposition::Inline)),
        expires_at: OffsetDateTime::from_unix_timestamp(i64::try_from(expires).unwrap_or(i64::MAX))
            .map_err(FileError::infra)?,
    };
    // A fresh signature on every call: never cache this answer either.
    let document = Document::new(Resource::new(&FILE_LINKS, id, attributes));
    Ok(([(header::CACHE_CONTROL, "private, no-store")], document).into_response())
}
