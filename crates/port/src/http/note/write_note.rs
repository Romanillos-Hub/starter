//! `POST /notes`: write a note.
use app::{command::WriteNote, io::NoteView};
use axum::{
    extract::{OriginalUri, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use common::{
    auth::AuthActor,
    error::{ApiError, InvalidAttributes},
    jsonapi::{Document, RequestDocument},
};
use domain::note::{Body, NoteError, NoteId, Title};
use serde::Deserialize;

use super::note_resource::{NOTES, note_resource};
use crate::http::HttpState;

/// The attributes of `WriteNoteDocument`. Lengths are NOT checked here:
/// `Title::new` and `Body::new` are the one place that knows the rules.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WriteNoteAttributes {
    title: String,
    body: String,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    OriginalUri(uri): OriginalUri,
    document: RequestDocument,
) -> Result<Response, ApiError> {
    let (id, sent): (NoteId, WriteNoteAttributes) = document.create(&NOTES)?;
    // Wire primitives -> value objects. The failures here are the 400.
    let mut invalid = InvalidAttributes::default();
    let title = invalid.check("title", Title::new(&sent.title));
    let body = invalid.check("body", Body::new(&sent.body));
    let (Some(title), Some(body)) = (title, body) else {
        return Err(invalid.into());
    };
    let cmd = WriteNote {
        note_id: id,
        actor,
        title,
        body,
    };
    let note = state
        .app
        .command
        .write_note
        .handle(cmd)
        .await
        .map_err(|e| match e {
            NoteError::AlreadyExists => ApiError::from(e).at("/data/id"),
            e => e.into(),
        })?;
    let document = Document::new(note_resource(NoteView::from(&note)));
    let location = format!("{}/{id}", uri.path());
    Ok((
        StatusCode::CREATED,
        [(header::LOCATION, location)],
        document,
    )
        .into_response())
}
