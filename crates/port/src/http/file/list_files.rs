//! `GET /files`: the files the caller may see, a page at a time.
use app::query::ListFiles;
use axum::extract::State;
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, PageQuery},
};

use super::file_resource::{FileResource, file_resource};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    query: PageQuery,
) -> Result<Document<Vec<FileResource>>, ApiError> {
    let page = query.request();
    let files = state
        .app
        .query
        .list_files
        .handle(ListFiles { actor, page })
        .await?;
    Ok(query.document(files, file_resource))
}
