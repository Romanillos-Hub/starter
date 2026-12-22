use std::sync::Arc;

use super::OrganizationReadModel;
use crate::{io::MembershipView, membership_access};
use domain::{
    Actor,
    organization::{MembershipId, OrganizationError, OrganizationRepository},
};

pub struct GetMembership {
    pub membership_id: MembershipId,
    pub actor: Actor,
}

pub struct GetMembershipHandler {
    organizations: Arc<dyn OrganizationRepository>,
    organizations_read: Arc<dyn OrganizationReadModel>,
}

impl GetMembershipHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        organizations_read: Arc<dyn OrganizationReadModel>,
    ) -> Self {
        Self {
            organizations,
            organizations_read,
        }
    }

    #[tracing::instrument(name = "query.get_membership", skip_all, err(level = "debug"),
        fields(membership_id = %q.membership_id))]
    pub async fn handle(&self, q: GetMembership) -> Result<MembershipView, OrganizationError> {
        let id = q.membership_id;
        let member = membership_access::for_membership(&*self.organizations, id, &q.actor).await?;
        self.organizations_read.membership(&member, id).await
    }
}
