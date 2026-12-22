//! HTTP ports, one module per resource of `api/openapi` (`note.rs` +
//! `note/<operation>.rs`). `router` is the JSON API the server nests under
//! `/api`: every body a JSON:API document (`common::jsonapi`), every route
//! behind the correlation-id middleware, every handler authenticated through
//! `common::auth::AuthActor` (`AuthViewer` where anyone may read).
mod activity;
pub mod file;
pub mod identity;
mod membership;
pub mod note;
mod organization;
mod sign_up;

use std::sync::Arc;

use app::Application;
use axum::{Router, extract::FromRef, middleware};
use common::{auth::Authenticator, jsonapi, rate_limit::RateLimit, web::correlation_id};

#[derive(Clone)]
pub struct HttpState {
    pub(crate) app: Arc<Application>,
    pub(crate) auth: Arc<dyn Authenticator>,
    pub(crate) file: file::FileHttpConfig,
}

impl FromRef<HttpState> for Arc<dyn Authenticator> {
    fn from_ref(state: &HttpState) -> Self {
        state.auth.clone()
    }
}

/// `public_write_limit`: `PUBLIC_WRITE_RATE_LIMIT_PER_MINUTE`, for
/// `public_writes` only.
pub fn router(
    app: Arc<Application>,
    auth: Arc<dyn Authenticator>,
    file: file::FileHttpConfig,
    public_write_limit: &RateLimit,
) -> Router {
    let routes = Router::new()
        .merge(public_write_limit.layer(public_writes()))
        .merge(note::router())
        .merge(file::router(&file))
        .merge(identity::router())
        .merge(organization::router())
        .merge(membership::router())
        .merge(activity::router())
        .merge(sign_up::router());
    jsonapi::layer(routes)
        .layer(middleware::from_fn(correlation_id))
        .with_state(HttpState { app, auth, file })
}

/// The writes nobody has to sign in for (a comment, a sign-up): under a
/// strict limit of their own as well as the general one. None yet. A
/// resource that has one gives it in a router of its own, with only the
/// `POST` (the same path may have its other methods in `router`), and it is
/// merged here: `.merge(booking::public_writes())`.
fn public_writes() -> Router<HttpState> {
    Router::new()
}
