//! `GET /files/{id}`: one file's facts.
use app::query::GetFile;
use axum::extract::{Path, State, rejection::PathRejection};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::file::FileId;

use super::file_resource::{FileResource, file_resource};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<FileId>, PathRejection>,
) -> Result<Document<FileResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let file = state
        .app
        .query
        .get_file
        .handle(GetFile { file_id: id, actor })
        .await?;
    Ok(Document::new(file_resource(file)))
}
