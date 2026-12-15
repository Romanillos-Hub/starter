//! `GET /notes`: the notes the caller may see, a page at a time (`NotePage`).
use app::query::ListNotes;
use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use common::{auth::AuthActor, error::ApiError};

use super::note_response::NoteResponse;
use crate::http::{HttpState, page_query::PageQuery, page_response::PageResponse};

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Json<PageResponse<NoteResponse>>, ApiError> {
    let Query(query) = query.map_err(ApiError::invalid_request)?;
    let page = query.into();
    let notes = state
        .app
        .query
        .list_notes
        .handle(ListNotes { actor, page })
        .await?;
    Ok(Json(notes.into()))
}
