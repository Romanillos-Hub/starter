//! `PATCH /notes/{id}`: edit a note.
use app::{command::EditNote, io::NoteView};
use axum::extract::{Path, State, rejection::PathRejection};
use common::{
    auth::AuthActor,
    error::{ApiError, InvalidAttributes},
    jsonapi::{Document, RequestDocument, present},
};
use domain::note::{Body, NoteId, Title};
use serde::Deserialize;

use super::note_resource::{NOTES, NoteResource, note_resource};
use crate::http::HttpState;

/// The attributes of `EditNoteDocument`. One that is absent keeps its value.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EditNoteAttributes {
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    body: Option<String>,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<NoteId>, PathRejection>,
    document: RequestDocument,
) -> Result<Document<NoteResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let sent: EditNoteAttributes = document.update(&NOTES, id)?;
    let mut invalid = InvalidAttributes::default();
    let title = sent.title.as_deref().map(Title::new).transpose();
    let title = invalid.check("title", title);
    let body = sent.body.as_deref().map(Body::new).transpose();
    let body = invalid.check("body", body);
    let (Some(title), Some(body)) = (title, body) else {
        return Err(invalid.into());
    };
    let cmd = EditNote {
        note_id: id,
        actor,
        title,
        body,
    };
    let note = state.app.command.edit_note.handle(cmd).await?;
    Ok(Document::new(note_resource(NoteView::from(&note))))
}
