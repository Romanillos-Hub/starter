//! HTTP port for `api/openapi/note.yaml` (nested under `/api` by the
//! service): the routes, and one file per operation. Handlers translate,
//! call the application, translate back. A wire type used by one operation
//! lives in its file; one shared by several gets its own (`note_resource`).
mod delete_note;
mod edit_note;
mod get_note;
mod list_notes;
mod note_resource;
mod write_note;

use axum::{Router, routing::get};

use super::HttpState;

/// The paths are the API contract (plural, as in the spec).
pub fn router() -> Router<HttpState> {
    Router::new()
        .route("/notes", get(list_notes::handle).post(write_note::handle))
        .route(
            "/notes/{id}",
            get(get_note::handle)
                .patch(edit_note::handle)
                .delete(delete_note::handle),
        )
}
