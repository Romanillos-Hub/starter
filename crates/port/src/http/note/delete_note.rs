//! `DELETE /notes/{id}`: delete a note.
use app::command::DeleteNote;
use axum::{
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use common::{auth::AuthActor, error::ApiError};
use domain::note::NoteId;

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<NoteId>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = DeleteNote { note_id: id, actor };
    state.app.command.delete_note.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}
