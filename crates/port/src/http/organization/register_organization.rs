//! `POST /organizations`: register an organization and manage it.
use app::{command::RegisterOrganization, io::OrganizationView};
use axum::{
    extract::{OriginalUri, State},
    response::Response,
};
use common::{
    auth::AuthActor,
    error::{ApiError, InvalidAttributes},
    jsonapi::{Document, RequestDocument},
};
use domain::organization::{MemberRole, OrganizationError, OrganizationId, OrganizationName};
use serde::Deserialize;

use super::organization_resource::{ORGANIZATIONS, organization_resource};

use crate::http::HttpState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RegisterOrganizationAttributes {
    name: String,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    OriginalUri(uri): OriginalUri,
    document: RequestDocument,
) -> Result<Response, ApiError> {
    let (id, sent): (OrganizationId, RegisterOrganizationAttributes) =
        document.create(&ORGANIZATIONS)?;
    let mut invalid = InvalidAttributes::default();
    let Some(name) = invalid.check("name", OrganizationName::new(&sent.name)) else {
        return Err(invalid.into());
    };
    let cmd = RegisterOrganization {
        organization_id: id,
        actor,
        name,
    };
    let organization = state.app.command.register_organization.handle(cmd).await;
    let organization = organization.map_err(|e| match e {
        OrganizationError::AlreadyExists => ApiError::from(e).at("/data/id"),
        e => e.into(),
    })?;
    let view = OrganizationView::new(&organization, MemberRole::Manager);
    Ok(Document::new(organization_resource(view)).created(&uri))
}
