use std::sync::Arc;

use super::OrganizationReadModel;
use crate::io::OrganizationView;
use common::paginate::{Page, PageRequest};
use domain::{Actor, organization::OrganizationError};

pub struct ListOrganizations {
    pub actor: Actor,
    pub page: PageRequest,
}

pub struct ListOrganizationsHandler {
    organizations_read: Arc<dyn OrganizationReadModel>,
}

impl ListOrganizationsHandler {
    pub fn new(organizations_read: Arc<dyn OrganizationReadModel>) -> Self {
        Self { organizations_read }
    }

    #[tracing::instrument(name = "query.list_organizations", skip_all, err(level = "debug"))]
    pub async fn handle(
        &self,
        q: ListOrganizations,
    ) -> Result<Page<OrganizationView>, OrganizationError> {
        self.organizations_read
            .organizations_of(&q.actor, q.page)
            .await
    }
}
