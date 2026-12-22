use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    organization::{Membership, MembershipId, OrganizationError, OrganizationRepository},
};

/// Make a manager a plain member.
pub struct DemoteMember {
    pub membership_id: MembershipId,
    pub actor: Actor,
}

pub struct DemoteMemberHandler {
    organizations: Arc<dyn OrganizationRepository>,
    clock: Arc<dyn Clock>,
}

impl DemoteMemberHandler {
    pub fn new(organizations: Arc<dyn OrganizationRepository>, clock: Arc<dyn Clock>) -> Self {
        Self {
            organizations,
            clock,
        }
    }

    /// Answers the membership as saved.
    #[tracing::instrument(name = "command.demote_member", skip_all, err(level = "debug"),
        fields(membership_id = %cmd.membership_id))]
    pub async fn handle(&self, cmd: DemoteMember) -> Result<Membership, OrganizationError> {
        let now = self.clock.now();
        let id = cmd.membership_id;
        let member =
            membership_access::for_membership(&*self.organizations, id, &cmd.actor).await?;
        self.organizations
            .update_membership(
                &member,
                id,
                Box::new(move |membership, others_manage| {
                    membership.demote(&member, others_manage, now)
                }),
            )
            .await
    }
}
