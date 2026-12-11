//! `GET /files/{id}/links`: short-lived signed links to the bytes.
use app::query::GetFile;
use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::header,
    response::{IntoResponse, Response},
};
use common::{
    auth::AuthActor,
    error::ApiError,
    file::{self, Disposition},
};
use domain::file::{FileError, FileId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::file_link_claims::FileLinkClaims;
use crate::http::HttpState;

/// `FileLinks`.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) struct FileLinksResponse {
    pub download: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// Signs links only for someone who may see the file (the query checks).
pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let file = state
        .app
        .query
        .get_file
        .handle(GetFile {
            file_id: FileId::from_uuid(id),
            actor,
        })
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
    let body = FileLinksResponse {
        download: link(Disposition::Attachment),
        view: file::can_show_inline(&file.content_type).then(|| link(Disposition::Inline)),
        expires_at: OffsetDateTime::from_unix_timestamp(i64::try_from(expires).unwrap_or(i64::MAX))
            .map_err(FileError::infra)?,
    };
    // A fresh signature on every call: never cache this answer either.
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(body)).into_response())
}
