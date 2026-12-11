//! `POST /notes`: write a note.
use app::command::WriteNote;
use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use common::{auth::AuthActor, error::ApiError};
use domain::note::{Body, NoteId, Title};
use serde::Deserialize;
use uuid::Uuid;

use crate::http::HttpState;

/// `WriteNote`. Lengths are NOT checked here: `Title::new` and `Body::new`
/// are the one place that knows the rules.
#[derive(Debug, Deserialize)]
pub(super) struct WriteNoteBody {
    id: Uuid,
    title: String,
    body: String,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    body: Result<Json<WriteNoteBody>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = body.map_err(ApiError::invalid_request)?;
    // Wire primitives -> value objects. A failure here is the 400.
    let cmd = WriteNote {
        note_id: NoteId::from_uuid(body.id),
        actor,
        title: Title::new(&body.title)?,
        body: Body::new(&body.body)?,
    };
    let id = cmd.note_id.as_uuid();
    state.app.command.write_note.handle(cmd).await?;
    // Relative to the API base, as the spec says.
    let location = format!("/notes/{id}");
    Ok((StatusCode::CREATED, [(header::LOCATION, location)]).into_response())
}
