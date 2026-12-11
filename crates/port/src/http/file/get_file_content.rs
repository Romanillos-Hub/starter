//! `GET /files/{id}/content/{token}`: the bytes, for whoever holds a signed link.
use app::query::GetFileContent;
use axum::{
    extract::{Path, State},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use common::{
    error::ApiError,
    file::{self, LinkError},
};
use domain::file::{FileError, FileId};
use uuid::Uuid;

use super::file_link_claims::FileLinkClaims;
use crate::http::HttpState;

/// No bearer token here: the signed link is the credential. It names the
/// person it was made for, and their access is checked again now.
pub(super) async fn handle(
    State(state): State<HttpState>,
    Path((id, token)): Path<(String, String)>,
) -> Response {
    let served = async {
        let claims = state
            .file
            .links
            .verify(&token, (state.file.now)())
            .map_err(|e| match e {
                LinkError::Expired => FileError::LinkExpired,
                LinkError::Invalid => FileError::NotFound,
            })?;
        let claims = FileLinkClaims::decode(&claims).ok_or(FileError::NotFound)?;
        // A link is for one file: the id in the path must be the signed one.
        if Uuid::parse_str(&id).ok() != Some(claims.file) {
            return Err(FileError::NotFound);
        }
        let found = state
            .app
            .query
            .get_file_content
            .handle(GetFileContent {
                file_id: FileId::from_uuid(claims.file),
                actor: claims.actor,
            })
            .await?;
        Ok::<_, FileError>(file::file_response(
            found.bytes,
            &found.file.content_type,
            &found.file.name,
            claims.disposition,
        ))
    };
    match served.await {
        Ok(response) => response,
        Err(e) => {
            let mut response = ApiError::from(e).into_response();
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
    }
}
