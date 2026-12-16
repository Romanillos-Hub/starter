//! Two routers:
//!
//! - `oauth_router`: the OAuth 2.0 endpoints, `POST /oauth/token` (RFC 6749) and
//!   `POST /oauth/revoke` (RFC 7009). Unlike the rest of the hub's APIs they
//!   speak the OAuth wire format, not JSON:API:
//!   form-encoded request, `error` / `error_description` on failure. That is
//!   what lets standard OAuth client libraries talk to them. Put this router
//!   under the strict `AUTH_RATE_LIMIT_PER_MINUTE` limit.
//! - `router`: identity's part of the JSON API (`GET /me`), described by
//!   `api/openapi/identity.yaml`, merged into `crate::http::router` and
//!   authenticated like every other route (`common::auth::AuthActor`).
mod get_me;
mod oauth_response;
mod revoke;
mod token;
mod user_resource;

use std::sync::Arc;

use app::Application;
use axum::{
    Router,
    routing::{get, post},
};

pub(crate) use self::user_resource::USERS;
use super::HttpState;

pub fn oauth_router(app: Arc<Application>) -> Router {
    Router::new()
        .route("/oauth/token", post(token::handle))
        .route("/oauth/revoke", post(revoke::handle))
        .with_state(app)
}

/// `GET /me` (nested under `/api` with the rest of the JSON API).
pub fn router() -> Router<HttpState> {
    Router::new().route("/me", get(get_me::handle))
}
