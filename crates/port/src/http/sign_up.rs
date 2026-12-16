//! HTTP port for `api/openapi/sign_up.yaml`: see `note.rs`. A sign-up is all
//! relationships: the client says which activity, and nothing else.
mod cancel_sign_up;
mod get_sign_up;
mod list_sign_ups;
mod sign_up_for_activity;
mod sign_up_resource;

use axum::{
    Router,
    routing::{get, post},
};

use super::HttpState;

pub fn router() -> Router<HttpState> {
    Router::new()
        .route(
            "/sign-ups",
            get(list_sign_ups::handle).post(sign_up_for_activity::handle),
        )
        .route("/sign-ups/{id}", get(get_sign_up::handle))
        .route("/sign-ups/{id}/cancel", post(cancel_sign_up::handle))
}
