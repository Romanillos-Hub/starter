//! `GET /files`: the files the caller may see, a page at a time (`FilePage`).
use app::query::ListFiles;
use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use common::{auth::AuthActor, error::ApiError};

use super::file_response::FileResponse;
use crate::http::{HttpState, page_query::PageQuery, page_response::PageResponse};

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Json<PageResponse<FileResponse>>, ApiError> {
    let Query(query) = query.map_err(ApiError::invalid_request)?;
    let page = query.into();
    let files = state
        .app
        .query
        .list_files
        .handle(ListFiles { actor, page })
        .await?;
    Ok(Json(files.into()))
}
