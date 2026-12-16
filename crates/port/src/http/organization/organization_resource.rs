//! `OrganizationResource` of `api/openapi/organization.yaml`.
use app::io::OrganizationView;
use common::jsonapi::{Resource, ResourceType};
use serde::Serialize;
use time::OffsetDateTime;

pub(crate) const ORGANIZATIONS: ResourceType = ResourceType {
    name: "organizations",
    read_only: &["role", "createdAt", "updatedAt"],
};

pub(super) type OrganizationResource = Resource<OrganizationAttributes>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OrganizationAttributes {
    name: String,
    /// What the person asking is in it.
    role: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

pub(super) fn organization_resource(organization: OrganizationView) -> OrganizationResource {
    let attributes = OrganizationAttributes {
        name: organization.name,
        role: organization.role.as_str(),
        created_at: organization.created_at,
        updated_at: organization.updated_at,
    };
    Resource::new(&ORGANIZATIONS, organization.id, attributes)
}
