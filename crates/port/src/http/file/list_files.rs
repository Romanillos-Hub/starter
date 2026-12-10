//! `GET /files`: the files the caller may see.
use app::query::VisibleFiles;
use axum::{Json, extract::State};
use common::{auth::AuthActor, error::ApiError};

use super::{to_wire, wire::FileResponse};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Json<Vec<FileResponse>>, ApiError> {
    let files = state
        .app
        .query
        .visible_files
        .handle(VisibleFiles { actor })
        .await?;
    Ok(Json(files.into_iter().map(to_wire).collect()))
}
