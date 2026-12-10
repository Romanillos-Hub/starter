//! HTTP port for `api/openapi/notes.yaml` (nested under `/api` by the
//! server). Handlers translate, call the application, translate back.
pub mod auth;
pub mod types;

use std::{collections::BTreeMap, sync::Arc};

use axum::{
    Json, Router,
    extract::{
        Path, Request, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use kit::messaging::with_correlation_id;
use uuid::Uuid;

use self::{
    auth::{AuthActor, Authenticator},
    types::{EditNoteBody, ErrorBody, NoteResponse, WriteNoteBody},
};
use crate::{
    app::{
        Application,
        command::{DeleteNote, EditNote, WriteNote},
        query::{NoteById, NoteView, VisibleNotes},
    },
    domain::{Body, ErrorKind, NoteError, NoteId, Title},
};

#[derive(Clone)]
pub struct HttpState {
    app: Arc<Application>,
    auth: Arc<dyn Authenticator>,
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

// --- Errors: the ONE place a domain error becomes an HTTP status ----------

pub struct ApiError {
    status: StatusCode,
    body: ErrorBody,
}

impl ApiError {
    fn plain(status: StatusCode, slug: &str, message: &str) -> Self {
        Self {
            status,
            body: ErrorBody {
                slug: slug.to_owned(),
                message: message.to_owned(),
                params: BTreeMap::default(),
            },
        }
    }

    fn unauthenticated() -> Self {
        Self::plain(
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "authentication required",
        )
    }

    /// Malformed JSON, a missing field, a path id that is not a UUID.
    fn invalid_request(rejection: impl std::fmt::Display) -> Self {
        tracing::debug!(%rejection, "invalid request");
        Self::plain(
            StatusCode::BAD_REQUEST,
            "invalid-request",
            "the request is malformed",
        )
    }
}

impl From<NoteError> for ApiError {
    fn from(err: NoteError) -> Self {
        let status = match err.kind() {
            ErrorKind::IncorrectInput => StatusCode::BAD_REQUEST,
            ErrorKind::NotFound => StatusCode::NOT_FOUND,
            ErrorKind::Conflict => StatusCode::CONFLICT,
            ErrorKind::Internal => {
                // The cause goes to the log, never to the client.
                tracing::error!(error = ?err, "request failed with an internal error");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        if err.kind() == ErrorKind::Internal {
            return Self::plain(status, err.slug(), "internal error");
        }
        Self {
            status,
            body: ErrorBody {
                slug: err.slug().to_owned(),
                message: err.to_string(),
                params: err
                    .params()
                    .into_iter()
                    .map(|(name, value)| (name.to_owned(), value.into()))
                    .collect(),
            },
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}

// --- Middleware -----------------------------------------------------------

/// Take the caller's `x-request-id` or mint one, make it the correlation id
/// for everything this request causes (stored on outbox events, restored
/// when their handlers run), and echo it back.
async fn correlation_id(request: Request, next: Next) -> Response {
    let id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 128)
        .map_or_else(|| Uuid::now_v7().to_string(), str::to_owned);

    let mut response = with_correlation_id(id.clone(), next.run(request)).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}
