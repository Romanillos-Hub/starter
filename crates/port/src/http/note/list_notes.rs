//! `GET /notes`: the notes the caller may see, a page at a time.
use app::query::ListNotes;
use axum::extract::State;
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, PageQuery},
};

use super::note_resource::{NoteResource, note_resource};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    query: PageQuery,
) -> Result<Document<Vec<NoteResource>>, ApiError> {
    let page = query.request();
    let notes = state
        .app
        .query
        .list_notes
        .handle(ListNotes { actor, page })
        .await?;
    Ok(query.document(notes, note_resource))
}
