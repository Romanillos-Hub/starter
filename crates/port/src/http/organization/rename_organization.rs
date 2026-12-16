//! `PATCH /organizations/{id}`: change its name.
use app::{command::RenameOrganization, io::OrganizationView};
use axum::extract::{Path, State, rejection::PathRejection};
use common::{
    auth::AuthActor,
    error::{ApiError, InvalidAttributes},
    jsonapi::{Document, RequestDocument, present},
};
use domain::organization::{MemberRole, OrganizationId, OrganizationName};
use serde::Deserialize;

use super::organization_resource::{ORGANIZATIONS, OrganizationResource, organization_resource};

use crate::http::HttpState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenameOrganizationAttributes {
    #[serde(default, deserialize_with = "present")]
    name: Option<String>,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<OrganizationId>, PathRejection>,
    document: RequestDocument,
) -> Result<Document<OrganizationResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let sent: RenameOrganizationAttributes = document.update(&ORGANIZATIONS, id)?;
    let mut invalid = InvalidAttributes::default();
    let name = sent.name.as_deref().map(OrganizationName::new).transpose();
    let Some(name) = invalid.check("name", name) else {
        return Err(invalid.into());
    };
    let cmd = RenameOrganization {
        organization_id: id,
        actor,
        name,
    };
    let organization = state.app.command.rename_organization.handle(cmd).await?;
    // Only a manager gets this far.
    let view = OrganizationView::new(&organization, MemberRole::Manager);
    Ok(Document::new(organization_resource(view)))
}
