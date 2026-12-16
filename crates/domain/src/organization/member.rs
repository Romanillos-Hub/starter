use super::{MembershipId, OrganizationError, OrganizationId};
use crate::{Actor, Role, UserId};

/// What a person may do in one organization. Not to be confused with
/// `common::auth::Role`, which is about the whole installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberRole {
    Member,
    Manager,
}

impl MemberRole {
    /// As stored and as the API writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Manager => "manager",
        }
    }
    /// A name never heard of grants nothing more than being a member.
    pub fn from_name(name: &str) -> Self {
        if name == "manager" {
            Self::Manager
        } else {
            Self::Member
        }
    }
}

/// Someone acting inside ONE organization: what `Actor` is for the whole
/// installation. `OrganizationRepository::member` is where they come from,
/// after checking it. Repositories of everything that belongs to an
/// organization take one and only reach that organization's rows, so reading
/// another tenant's data is not a check one can forget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    pub user: UserId,
    pub organization: OrganizationId,
    pub role: MemberRole,
    /// `None` for an administrator of the installation who does not belong
    /// to it: they manage every organization from outside.
    pub membership: Option<MembershipId>,
}

impl Member {
    /// Who `actor` is in an organization that exists, given their membership
    /// as stored. Repositories answer `OrganizationRepository::member` with it.
    pub fn resolve(
        organization: OrganizationId,
        actor: &Actor,
        stored: Option<(MembershipId, MemberRole)>,
    ) -> Result<Self, OrganizationError> {
        let role = match stored {
            _ if actor.role == Role::Admin => MemberRole::Manager,
            Some((_, role)) => role,
            None => return Err(OrganizationError::NotFound),
        };
        Ok(Self {
            user: actor.id,
            organization,
            role,
            membership: stored.map(|(id, _)| id),
        })
    }

    pub fn manages(&self) -> bool {
        self.role == MemberRole::Manager
    }

    pub fn must_manage(&self) -> Result<(), ManagersOnly> {
        if self.manages() {
            Ok(())
        } else {
            Err(ManagersOnly)
        }
    }
}

/// The actor belongs to the organization but does not manage it. They can see
/// that it exists, so this is a "forbidden" and not a "not found".
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("only the managers of the organization can do this")]
pub struct ManagersOnly;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stranger_finds_nothing_and_an_administrator_manages() {
        let org = OrganizationId::generate();
        let who = |role| Actor {
            id: UserId::generate(),
            role,
        };
        let (person, admin) = (who(Role::Member), who(Role::Admin));
        let stored = Some((MembershipId::generate(), MemberRole::Member));
        assert!(matches!(
            Member::resolve(org, &person, None),
            Err(OrganizationError::NotFound)
        ));
        assert!(!Member::resolve(org, &person, stored).unwrap().manages());
        assert!(Member::resolve(org, &admin, None).unwrap().manages());
        assert!(Member::resolve(org, &admin, stored).unwrap().manages());
    }
}
