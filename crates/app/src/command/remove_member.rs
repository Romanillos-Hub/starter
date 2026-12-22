use std::sync::Arc;

use crate::membership_access;
use domain::{
    Actor,
    organization::{MembershipId, OrganizationError, OrganizationRepository},
};

/// Remove someone from an organization, or leave it.
pub struct RemoveMember {
    pub membership_id: MembershipId,
    pub actor: Actor,
}

pub struct RemoveMemberHandler {
    organizations: Arc<dyn OrganizationRepository>,
}

impl RemoveMemberHandler {
    pub fn new(organizations: Arc<dyn OrganizationRepository>) -> Self {
        Self { organizations }
    }

    #[tracing::instrument(name = "command.remove_member", skip_all, err(level = "debug"),
        fields(membership_id = %cmd.membership_id))]
    pub async fn handle(&self, cmd: RemoveMember) -> Result<(), OrganizationError> {
        let id = cmd.membership_id;
        let member =
            membership_access::for_membership(&*self.organizations, id, &cmd.actor).await?;
        self.organizations
            .remove_membership(
                &member,
                id,
                Box::new(move |membership, others_manage| {
                    membership.remove(&member, others_manage)
                }),
            )
            .await
    }
}
