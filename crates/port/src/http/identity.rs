//! Two routers:
//!
//! - `oauth_router`: the OAuth 2.0 endpoints, `POST /oauth/token` (RFC 6749) and
//!   `POST /oauth/revoke` (RFC 7009). Unlike the rest of the hub's APIs they
//!   speak the OAuth wire format, not the hub's `{slug, message}`:
//!   form-encoded request, `error` / `error_description` on failure. That is
//!   what lets standard OAuth client libraries talk to them. Put this router
//!   under the strict `AUTH_RATE_LIMIT_PER_MINUTE` limit.
//! - `router`: identity's part of the JSON API (`GET /me`), described by
//!   `api/openapi/identity.yaml`, merged into `crate::http::router` and
//!   authenticated like every other route (`common::auth::AuthActor`).
mod me;
mod revoke;
mod token;

use std::sync::Arc;

use app::identity::Identity;
use axum::{
    Json, Router,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Serialize;

use super::HttpState;

pub fn oauth_router(identity: Arc<Identity>) -> Router {
    Router::new()
        .route("/oauth/token", post(token::handle))
        .route("/oauth/revoke", post(revoke::handle))
        .with_state(identity)
}

/// `GET /me` (nested under `/api` with the rest of the JSON API).
pub fn router() -> Router<HttpState> {
    Router::new().route("/me", get(me::handle))
}

#[derive(Serialize)]
struct OAuthError {
    error: &'static str,
    error_description: &'static str,
}

pub(super) fn error(
    status: StatusCode,
    error: &'static str,
    error_description: &'static str,
) -> Response {
    let mut response = no_store(Json(OAuthError {
        error,
        error_description,
    }));
    *response.status_mut() = status;
    response
}

/// Token responses must never be cached (RFC 6749 section 5.1).
pub(super) fn no_store(body: impl IntoResponse) -> Response {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::PRAGMA, "no-cache"),
        ],
        body,
    )
        .into_response()
}
