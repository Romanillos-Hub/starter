//! The two ways an `Organization` comes into existence: registered by
//! someone, or rehydrated from storage.
use time::OffsetDateTime;

use super::{
    MemberRole, Membership, MembershipId, Organization, OrganizationEvent, OrganizationId,
    OrganizationName, OrganizationRegistered,
};
use crate::UserId;

impl Organization {
    /// Whoever registers it becomes its first manager.
    pub fn register(
        id: OrganizationId,
        by: UserId,
        email: String,
        name: OrganizationName,
        now: OffsetDateTime,
    ) -> (Self, Membership, Vec<OrganizationEvent>) {
        let manager = Membership::rehydrate(
            MembershipId::generate(),
            id,
            by,
            email,
            MemberRole::Manager,
            now,
            now,
        );
        let event = OrganizationEvent::Registered(OrganizationRegistered {
            organization_id: id,
            registered_by: by,
        });
        (Self::rehydrate(id, name, now, now), manager, vec![event])
    }

    /// Rehydration constructor, for repositories only.
    pub fn rehydrate(
        id: OrganizationId,
        name: OrganizationName,
        created_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            name,
            created_at,
            updated_at,
        }
    }
}
