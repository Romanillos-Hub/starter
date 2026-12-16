use time::OffsetDateTime;

use super::{Membership, MembershipId};
use crate::{
    UserId,
    organization::{
        Member, MemberAdded, MemberRole, OrganizationError, OrganizationEvent, OrganizationId,
    },
};

impl Membership {
    /// A manager adds someone who has an account.
    pub fn add(
        id: MembershipId,
        by: &Member,
        user: UserId,
        email: String,
        role: MemberRole,
        now: OffsetDateTime,
    ) -> Result<(Self, Vec<OrganizationEvent>), OrganizationError> {
        by.must_manage()?;
        let membership = Self::rehydrate(id, by.organization, user, email, role, now, now);
        let event = OrganizationEvent::MemberAdded(MemberAdded {
            organization_id: by.organization,
            membership_id: id,
            user_id: user,
            added_by: by.user,
        });
        Ok((membership, vec![event]))
    }

    /// Rehydration constructor, for repositories only.
    pub fn rehydrate(
        id: MembershipId,
        organization: OrganizationId,
        user: UserId,
        email: String,
        role: MemberRole,
        created_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            organization,
            user,
            email,
            role,
            created_at,
            updated_at,
        }
    }
}
