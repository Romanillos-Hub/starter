use domain::organization::{MemberRole, Organization, OrganizationId};
use time::OffsetDateTime;

/// An organization as one person sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct OrganizationView {
    pub id: OrganizationId,
    pub name: String,
    /// What the person asking is in it.
    pub role: MemberRole,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl OrganizationView {
    pub fn new(organization: &Organization, role: MemberRole) -> Self {
        Self {
            id: organization.id(),
            name: organization.name().as_str().to_owned(),
            role,
            created_at: organization.created_at(),
            updated_at: organization.updated_at(),
        }
    }
}
