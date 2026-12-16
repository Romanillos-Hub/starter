//! `GET /notes/{id}`: one note.
use app::query::GetNote;
use axum::extract::{Path, State, rejection::PathRejection};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::note::NoteId;

use super::note_resource::{NoteResource, note_resource};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<NoteId>, PathRejection>,
) -> Result<Document<NoteResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let note = state
        .app
        .query
        .get_note
        .handle(GetNote { note_id: id, actor })
        .await?;
    Ok(Document::new(note_resource(note)))
}
