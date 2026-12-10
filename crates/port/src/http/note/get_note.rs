//! `GET /notes/{id}`: one note.
use app::query::NoteById;
use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
};
use common::{auth::AuthActor, error::ApiError};
use domain::note::NoteId;
use uuid::Uuid;

use super::{to_wire, wire::NoteResponse};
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
        .note_by_id
        .handle(NoteById {
            note_id: NoteId::from_uuid(id),
            actor,
        })
        .await?;
    Ok(Json(to_wire(note)))
}
