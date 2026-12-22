use std::sync::Arc;

use super::OrganizationReadModel;
use crate::io::OrganizationView;
use domain::{
    Actor,
    organization::{OrganizationError, OrganizationId, OrganizationRepository},
};

pub struct GetOrganization {
    pub organization_id: OrganizationId,
    pub actor: Actor,
}

pub struct GetOrganizationHandler {
    organizations: Arc<dyn OrganizationRepository>,
    organizations_read: Arc<dyn OrganizationReadModel>,
}

impl GetOrganizationHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        organizations_read: Arc<dyn OrganizationReadModel>,
    ) -> Self {
        Self {
            organizations,
            organizations_read,
        }
    }

    #[tracing::instrument(name = "query.get_organization", skip_all, err(level = "debug"),
        fields(organization_id = %q.organization_id))]
    pub async fn handle(&self, q: GetOrganization) -> Result<OrganizationView, OrganizationError> {
        let member = self
            .organizations
            .member(q.organization_id, &q.actor)
            .await?;
        self.organizations_read.organization(&member).await
    }
}
