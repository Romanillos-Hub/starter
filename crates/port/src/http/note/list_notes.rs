//! `GET /notes`: the notes the caller may see.
use app::query::VisibleNotes;
use axum::{Json, extract::State};
use common::{auth::AuthActor, error::ApiError};

use super::{to_wire, wire::NoteResponse};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Json<Vec<NoteResponse>>, ApiError> {
    let notes = state
        .app
        .query
        .visible_notes
        .handle(VisibleNotes { actor })
        .await?;
    Ok(Json(notes.into_iter().map(to_wire).collect()))
}
