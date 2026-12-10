//! HTTP port for `api/openapi/note.yaml` (nested under `/api` by the
//! service): the routes, and one file per operation. Handlers translate,
//! call the application, translate back.
mod delete_note;
mod edit_note;
mod get_note;
mod list_notes;
pub mod wire;
mod write_note;

use app::dto::NoteView;
use axum::{Router, routing::get};

use self::wire::NoteResponse;
use super::HttpState;

/// The paths are the API contract (plural, as in the spec).
pub fn router() -> Router<HttpState> {
    Router::new()
        .route("/notes", get(list_notes::handle).post(write_note::handle))
        .route(
            "/notes/{id}",
            get(get_note::handle)
                .put(edit_note::handle)
                .delete(delete_note::handle),
        )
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
