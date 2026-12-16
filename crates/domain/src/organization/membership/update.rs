//! How a `Membership` changes. An organization always has a manager: the
//! changes that could leave it without one are told whether there are others
//! (`others_manage`), which the repository counts under its lock.
use time::OffsetDateTime;

use super::Membership;
use crate::organization::{
    Member, MemberRemoved, MemberRole, MemberRoleChanged, OrganizationError, OrganizationEvent,
};

impl Membership {
    pub fn promote(
        &mut self,
        by: &Member,
        now: OffsetDateTime,
    ) -> Result<Vec<OrganizationEvent>, OrganizationError> {
        by.must_manage()?;
        Ok(self.become_role(MemberRole::Manager, by, now))
    }

    pub fn demote(
        &mut self,
        by: &Member,
        others_manage: bool,
        now: OffsetDateTime,
    ) -> Result<Vec<OrganizationEvent>, OrganizationError> {
        by.must_manage()?;
        self.keep_a_manager(others_manage)?;
        Ok(self.become_role(MemberRole::Member, by, now))
    }

    /// Managers remove anyone; everyone can leave.
    pub fn remove(
        &self,
        by: &Member,
        others_manage: bool,
    ) -> Result<Vec<OrganizationEvent>, OrganizationError> {
        if by.user != self.user {
            by.must_manage()?;
        }
        self.keep_a_manager(others_manage)?;
        Ok(vec![OrganizationEvent::MemberRemoved(MemberRemoved {
            organization_id: self.organization,
            membership_id: self.id,
            user_id: self.user,
            removed_by: by.user,
        })])
    }

    fn keep_a_manager(&self, others_manage: bool) -> Result<(), OrganizationError> {
        if self.role == MemberRole::Manager && !others_manage {
            Err(OrganizationError::LastManager)
        } else {
            Ok(())
        }
    }

    /// Becoming what one already is changes nothing.
    fn become_role(
        &mut self,
        role: MemberRole,
        by: &Member,
        now: OffsetDateTime,
    ) -> Vec<OrganizationEvent> {
        if self.role == role {
            return Vec::new();
        }
        self.role = role;
        self.updated_at = now;
        vec![OrganizationEvent::MemberRoleChanged(MemberRoleChanged {
            organization_id: self.organization,
            membership_id: self.id,
            role: role.as_str().to_owned(),
            changed_by: by.user,
        })]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        UserId,
        organization::{MembershipId, OrganizationId},
    };

    fn someone(role: MemberRole, organization: OrganizationId) -> (Member, Membership) {
        let (id, user) = (MembershipId::generate(), UserId::generate());
        let now = OffsetDateTime::now_utc();
        let membership =
            Membership::rehydrate(id, organization, user, "x@x.es".into(), role, now, now);
        let member = Member {
            user,
            organization,
            role,
            membership: Some(id),
        };
        (member, membership)
    }

    #[test]
    fn only_managers_change_roles() {
        let org = OrganizationId::generate();
        let now = OffsetDateTime::now_utc();
        let (manager, _) = someone(MemberRole::Manager, org);
        let (member, mut membership) = someone(MemberRole::Member, org);
        assert!(matches!(
            membership.promote(&member, now),
            Err(OrganizationError::ManagersOnly)
        ));
        assert_eq!(membership.promote(&manager, now).unwrap().len(), 1);
        assert_eq!(membership.role(), MemberRole::Manager);
        assert_eq!(membership.promote(&manager, now).unwrap(), vec![]);
        assert_eq!(membership.demote(&manager, true, now).unwrap().len(), 1);
        assert_eq!(membership.role(), MemberRole::Member);
    }

    // scenario: organizations / La última gestora no puede irse
    #[test]
    fn the_last_manager_stays_and_stays_a_manager() {
        let org = OrganizationId::generate();
        let (ana, mut membership) = someone(MemberRole::Manager, org);
        let now = OffsetDateTime::now_utc();
        assert!(matches!(
            membership.demote(&ana, false, now),
            Err(OrganizationError::LastManager)
        ));
        assert!(matches!(
            membership.remove(&ana, false),
            Err(OrganizationError::LastManager)
        ));
        assert!(membership.remove(&ana, true).is_ok());
    }

    #[test]
    fn everyone_can_leave_but_only_managers_remove_others() {
        let org = OrganizationId::generate();
        let (bea, beas) = someone(MemberRole::Member, org);
        let (carla, _) = someone(MemberRole::Member, org);
        let (manager, _) = someone(MemberRole::Manager, org);
        assert!(beas.remove(&bea, true).is_ok());
        assert!(beas.remove(&manager, true).is_ok());
        assert!(matches!(
            beas.remove(&carla, true),
            Err(OrganizationError::ManagersOnly)
        ));
    }
}
