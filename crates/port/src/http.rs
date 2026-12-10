//! HTTP ports, one module per resource of `api/openapi` (`note.rs` +
//! `note/<operation>.rs`). `router` is the JSON API the server nests under
//! `/api`: every route behind the correlation-id middleware, every handler
//! authenticated through `common::auth::AuthActor`.
pub mod file;
pub mod identity;
pub mod note;

use std::sync::Arc;

use app::{Application, identity::Identity};
use axum::{Router, extract::FromRef, middleware};
use common::{auth::Authenticator, web::correlation_id};

#[derive(Clone)]
pub struct HttpState {
    pub(crate) app: Arc<Application>,
    pub(crate) identity: Arc<Identity>,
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
    identity: Arc<Identity>,
    auth: Arc<dyn Authenticator>,
    file: file::FileHttpConfig,
) -> Router {
    Router::new()
        .merge(note::router())
        .merge(file::router(&file))
        .merge(identity::router())
        .layer(middleware::from_fn(correlation_id))
        .with_state(HttpState {
            app,
            identity,
            auth,
            file,
        })
}
