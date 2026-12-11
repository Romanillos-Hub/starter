//! `GET /files`: the files the caller may see.
use app::query::ListFiles;
use axum::{Json, extract::State};
use common::{auth::AuthActor, error::ApiError};

use super::file_response::FileResponse;
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Json<Vec<FileResponse>>, ApiError> {
    let files = state
        .app
        .query
        .list_files
        .handle(ListFiles { actor })
        .await?;
    Ok(Json(files.into_iter().map(FileResponse::from).collect()))
}
