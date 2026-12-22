use std::sync::Arc;

use crate::Clock;
use domain::{
    Actor,
    organization::{
        Organization, OrganizationError, OrganizationId, OrganizationName, OrganizationRepository,
    },
};

pub struct RenameOrganization {
    pub organization_id: OrganizationId,
    pub actor: Actor,
    /// `None` leaves it as it is.
    pub name: Option<OrganizationName>,
}

pub struct RenameOrganizationHandler {
    organizations: Arc<dyn OrganizationRepository>,
    clock: Arc<dyn Clock>,
}

impl RenameOrganizationHandler {
    pub fn new(organizations: Arc<dyn OrganizationRepository>, clock: Arc<dyn Clock>) -> Self {
        Self {
            organizations,
            clock,
        }
    }

    /// Answers the organization as saved.
    #[tracing::instrument(name = "command.rename_organization", skip_all, err(level = "debug"),
        fields(organization_id = %cmd.organization_id))]
    pub async fn handle(&self, cmd: RenameOrganization) -> Result<Organization, OrganizationError> {
        let now = self.clock.now();
        let member = self
            .organizations
            .member(cmd.organization_id, &cmd.actor)
            .await?;
        self.organizations
            .update(
                &member,
                Box::new(move |organization| organization.rename(&member, cmd.name, now)),
            )
            .await
    }
}
