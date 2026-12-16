use domain::{
    UserId,
    organization::{MemberRole, Membership, MembershipId, OrganizationId},
};
use time::OffsetDateTime;

/// A membership as the queries return it.
#[derive(Debug, Clone, PartialEq)]
pub struct MembershipView {
    pub id: MembershipId,
    pub organization_id: OrganizationId,
    pub user_id: UserId,
    pub email: String,
    pub role: MemberRole,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl From<&Membership> for MembershipView {
    fn from(membership: &Membership) -> Self {
        Self {
            id: membership.id(),
            organization_id: membership.organization(),
            user_id: membership.user(),
            email: membership.email().to_owned(),
            role: membership.role(),
            created_at: membership.created_at(),
            updated_at: membership.updated_at(),
        }
    }
}
