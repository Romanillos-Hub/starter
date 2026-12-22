use std::sync::Arc;

use crate::Clock;
use domain::{
    Actor,
    identity::{Email, UserStore},
    organization::{
        MemberRole, Membership, MembershipId, OrganizationError, OrganizationId,
        OrganizationRepository,
    },
};

/// Add someone who already has an account. Inviting those who do not needs
/// the sign-up this starter does not have yet.
pub struct AddMember {
    pub membership_id: MembershipId,
    pub actor: Actor,
    pub organization: OrganizationId,
    pub email: Email,
    pub role: MemberRole,
}

pub struct AddMemberHandler {
    organizations: Arc<dyn OrganizationRepository>,
    users: Arc<dyn UserStore>,
    clock: Arc<dyn Clock>,
}

impl AddMemberHandler {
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

    /// Answers the membership as saved.
    #[tracing::instrument(name = "command.add_member", skip_all, err(level = "debug"),
        fields(membership_id = %cmd.membership_id))]
    pub async fn handle(&self, cmd: AddMember) -> Result<Membership, OrganizationError> {
        let member = self
            .organizations
            .member(cmd.organization, &cmd.actor)
            .await?;
        // Before looking anyone up: only managers learn who has an account.
        member.must_manage()?;
        let person = self.users.by_email(&cmd.email).await;
        let person = person
            .map_err(OrganizationError::infra)?
            .filter(|person| !person.is_disabled())
            .ok_or(OrganizationError::PersonUnknown)?;
        let (membership, events) = Membership::add(
            cmd.membership_id,
            &member,
            person.id(),
            person.email().as_str().to_owned(),
            cmd.role,
            self.clock.now(),
        )?;
        self.organizations
            .add_membership(&membership, &events)
            .await?;
        Ok(membership)
    }
}
