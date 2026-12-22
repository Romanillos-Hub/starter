use std::sync::Arc;

use crate::Clock;
use domain::{
    Actor,
    identity::UserStore,
    organization::{
        Organization, OrganizationError, OrganizationId, OrganizationName, OrganizationRepository,
    },
};

pub struct RegisterOrganization {
    pub organization_id: OrganizationId,
    pub actor: Actor,
    pub name: OrganizationName,
}

pub struct RegisterOrganizationHandler {
    organizations: Arc<dyn OrganizationRepository>,
    users: Arc<dyn UserStore>,
    clock: Arc<dyn Clock>,
}

impl RegisterOrganizationHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        users: Arc<dyn UserStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            organizations,
            users,
            clock,
        }
    }

    /// Answers the organization as saved. Its manager is whoever registers it.
    #[tracing::instrument(name = "command.register_organization", skip_all, err(level = "debug"),
        fields(organization_id = %cmd.organization_id))]
    pub async fn handle(
        &self,
        cmd: RegisterOrganization,
    ) -> Result<Organization, OrganizationError> {
        let person = self.users.by_id(cmd.actor.id).await;
        let person = person
            .map_err(OrganizationError::infra)?
            .ok_or(OrganizationError::PersonUnknown)?;
        let (organization, manager, events) = Organization::register(
            cmd.organization_id,
            cmd.actor.id,
            person.email().as_str().to_owned(),
            cmd.name,
            self.clock.now(),
        );
        self.organizations
            .add(&organization, &manager, &events)
            .await?;
        Ok(organization)
    }
}
