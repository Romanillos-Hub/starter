//! `GET /organizations`: the ones the caller belongs to, a page at a time.
use app::query::ListOrganizations;
use axum::extract::State;
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, Parameters},
};

use super::organization_resource::{OrganizationResource, organization_resource};

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    parameters: Parameters,
) -> Result<Document<Vec<OrganizationResource>>, ApiError> {
    let page = parameters.page()?;
    let query = ListOrganizations { actor, page };
    let organizations = state.app.query.list_organizations.handle(query).await?;
    Ok(parameters.document(organizations, organization_resource))
}
