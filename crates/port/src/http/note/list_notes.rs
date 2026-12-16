//! `GET /notes`: the notes the caller may see, a page at a time.
use app::query::ListNotes;
use axum::extract::State;
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, Parameters},
};

use super::note_resource::{NoteResource, note_resource};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    parameters: Parameters,
) -> Result<Document<Vec<NoteResource>>, ApiError> {
    let page = parameters.page()?;
    let notes = state
        .app
        .query
        .list_notes
        .handle(ListNotes { actor, page })
        .await?;
    Ok(parameters.document(notes, note_resource))
}
