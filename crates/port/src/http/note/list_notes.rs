//! `GET /notes`: the notes the caller may see.
use app::query::ListNotes;
use axum::{Json, extract::State};
use common::{auth::AuthActor, error::ApiError};

use super::note_response::NoteResponse;
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Json<Vec<NoteResponse>>, ApiError> {
    let notes = state
        .app
        .query
        .list_notes
        .handle(ListNotes { actor })
        .await?;
    Ok(Json(notes.into_iter().map(NoteResponse::from).collect()))
}
