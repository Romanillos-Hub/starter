//! `PUT /notes/{id}`: edit a note.
use app::command::EditNote;
use axum::{
    Json,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
};
use common::{auth::AuthActor, error::ApiError};
use domain::note::{Body, NoteId, Title};
use serde::Deserialize;
use uuid::Uuid;

use crate::http::HttpState;

/// `EditNote`.
#[derive(Debug, Deserialize)]
pub(super) struct EditNoteBody {
    title: String,
    body: String,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<EditNoteBody>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let Json(body) = body.map_err(ApiError::invalid_request)?;
    let cmd = EditNote {
        note_id: NoteId::from_uuid(id),
        actor,
        title: Title::new(&body.title)?,
        body: Body::new(&body.body)?,
    };
    state.app.command.edit_note.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}
