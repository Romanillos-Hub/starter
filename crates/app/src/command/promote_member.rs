use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    organization::{Membership, MembershipId, OrganizationError, OrganizationRepository},
};

/// Make a member a manager.
pub struct PromoteMember {
    pub membership_id: MembershipId,
    pub actor: Actor,
}

pub struct PromoteMemberHandler {
    organizations: Arc<dyn OrganizationRepository>,
    clock: Arc<dyn Clock>,
}

impl PromoteMemberHandler {
    pub fn new(organizations: Arc<dyn OrganizationRepository>, clock: Arc<dyn Clock>) -> Self {
        Self {
            organizations,
            clock,
        }
    }

    /// Answers the membership as saved.
    #[tracing::instrument(name = "command.promote_member", skip_all, err(level = "debug"),
        fields(membership_id = %cmd.membership_id))]
    pub async fn handle(&self, cmd: PromoteMember) -> Result<Membership, OrganizationError> {
        let now = self.clock.now();
        let id = cmd.membership_id;
        let member =
            membership_access::for_membership(&*self.organizations, id, &cmd.actor).await?;
        self.organizations
            .update_membership(
                &member,
                id,
                Box::new(move |membership, _| membership.promote(&member, now)),
            )
            .await
    }
}
