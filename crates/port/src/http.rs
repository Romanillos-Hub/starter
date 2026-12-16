//! HTTP ports, one module per resource of `api/openapi` (`note.rs` +
//! `note/<operation>.rs`). `router` is the JSON API the server nests under
//! `/api`: every body a JSON:API document (`common::jsonapi`), every route
//! behind the correlation-id middleware, every handler authenticated through
//! `common::auth::AuthActor`.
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
use common::{auth::Authenticator, jsonapi, web::correlation_id};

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

pub fn router(
    app: Arc<Application>,
    auth: Arc<dyn Authenticator>,
    file: file::FileHttpConfig,
) -> Router {
    let routes = Router::new()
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
