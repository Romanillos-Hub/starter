//! HTTP port for `api/openapi/organization.yaml`: see `note.rs`.
mod get_organization;
mod list_organizations;
mod organization_resource;
mod register_organization;
mod rename_organization;

use axum::{Router, routing::get};

pub(super) use organization_resource::ORGANIZATIONS;

use super::HttpState;

pub fn router() -> Router<HttpState> {
    Router::new()
        .route(
            "/organizations",
            get(list_organizations::handle).post(register_organization::handle),
        )
        .route(
            "/organizations/{id}",
            get(get_organization::handle).patch(rename_organization::handle),
        )
}
