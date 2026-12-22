use std::sync::Arc;

use super::OrganizationReadModel;
use crate::io::MembershipView;
use common::paginate::{Page, PageRequest};
use domain::{
    Actor,
    organization::{OrganizationError, OrganizationId, OrganizationRepository},
};

pub struct ListMemberships {
    pub organization: OrganizationId,
    pub actor: Actor,
    pub page: PageRequest,
}

pub struct ListMembershipsHandler {
    organizations: Arc<dyn OrganizationRepository>,
    organizations_read: Arc<dyn OrganizationReadModel>,
}

impl ListMembershipsHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        organizations_read: Arc<dyn OrganizationReadModel>,
    ) -> Self {
        Self {
            organizations,
            organizations_read,
        }
    }

    #[tracing::instrument(name = "query.list_memberships", skip_all, err(level = "debug"))]
    pub async fn handle(
        &self,
        q: ListMemberships,
    ) -> Result<Page<MembershipView>, OrganizationError> {
        let member = self.organizations.member(q.organization, &q.actor).await?;
        self.organizations_read.memberships(&member, q.page).await
    }
}
