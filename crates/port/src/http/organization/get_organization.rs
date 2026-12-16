//! `GET /organizations/{id}`: one organization.
use app::query::GetOrganization;
use axum::extract::{Path, State, rejection::PathRejection};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::organization::OrganizationId;

use super::organization_resource::{OrganizationResource, organization_resource};

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<OrganizationId>, PathRejection>,
) -> Result<Document<OrganizationResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let query = GetOrganization {
        organization_id: id,
        actor,
    };
    let organization = state.app.query.get_organization.handle(query).await?;
    Ok(Document::new(organization_resource(organization)))
}
