//! HTTP port for `api/openapi/notes.yaml` (nested under `/api` by the
//! server). Handlers translate, call the application, translate back.
pub mod types;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::{StatusCode, header},
    middleware::{self},
    response::{IntoResponse, Response},
    routing::get,
};
use uuid::Uuid;

use self::types::{EditNoteBody, NoteResponse, WriteNoteBody};
use crate::{
    app::{
        Application,
        command::{DeleteNote, EditNote, WriteNote},
        query::{NoteById, NoteView, VisibleNotes},
    },
    domain::{Body, NoteId, Title},
};

use common::{
    auth::{AuthActor, Authenticator},
    error::ApiError,
    web::correlation_id,
};

#[derive(Clone)]
pub struct HttpState {
    app: Arc<Application>,
    auth: Arc<dyn Authenticator>,
}

impl axum::extract::FromRef<HttpState> for Arc<dyn Authenticator> {
    fn from_ref(state: &HttpState) -> Self {
        state.auth.clone()
    }
}

pub fn router(app: Arc<Application>, auth: Arc<dyn Authenticator>) -> Router {
    Router::new()
        .route("/notes", get(list_notes).post(write_note))
        .route(
            "/notes/{id}",
            get(get_note).put(edit_note).delete(delete_note),
        )
        .layer(middleware::from_fn(correlation_id))
        .with_state(HttpState { app, auth })
}

// --- Handlers --------------------------------------------------------------

async fn write_note(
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
    state.app.commands.write_note.handle(cmd).await?;
    // Relative to the API base, as the spec says.
    let location = format!("/notes/{id}");
    Ok((StatusCode::CREATED, [(header::LOCATION, location)]).into_response())
}

async fn list_notes(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Json<Vec<NoteResponse>>, ApiError> {
    let notes = state
        .app
        .queries
        .visible_notes
        .handle(VisibleNotes { actor })
        .await?;
    Ok(Json(notes.into_iter().map(to_wire).collect()))
}

async fn get_note(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<NoteResponse>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let note = state
        .app
        .queries
        .note_by_id
        .handle(NoteById {
            note_id: NoteId::from_uuid(id),
            actor,
        })
        .await?;
    Ok(Json(to_wire(note)))
}

async fn edit_note(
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
    state.app.commands.edit_note.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_note(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = DeleteNote {
        note_id: NoteId::from_uuid(id),
        actor,
    };
    state.app.commands.delete_note.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Read model -> wire type, field by field: the API and the read model can
/// then change independently.
fn to_wire(note: NoteView) -> NoteResponse {
    NoteResponse {
        id: note.id,
        title: note.title,
        body: note.body,
        owner_id: note.owner_id,
        created_at: note.created_at,
        updated_at: note.updated_at,
    }
}
