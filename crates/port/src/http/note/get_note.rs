//! `GET /notes/{id}`: one note.
use app::query::GetNote;
use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
};
use common::{auth::AuthActor, error::ApiError};
use domain::note::NoteId;
use uuid::Uuid;

use super::note_response::NoteResponse;
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<NoteResponse>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let note = state
        .app
        .query
        .get_note
        .handle(GetNote {
            note_id: NoteId::from_uuid(id),
            actor,
        })
        .await?;
    Ok(Json(note.into()))
}
