//! From an id to the `Member` a repository asks for: which organization the
//! thing is of, then who the actor is in it. A stranger gets the same "not
//! found" as if the thing did not exist.
use domain::{
    Actor,
    activity::{ActivityError, ActivityId, ActivityRepository, SignUpId},
    organization::{Member, MembershipId, OrganizationError, OrganizationRepository},
};

pub(crate) async fn for_membership(
    organizations: &dyn OrganizationRepository,
    id: MembershipId,
    actor: &Actor,
) -> Result<Member, OrganizationError> {
    let organization = organizations.organization_of(id).await?;
    let member = organizations.member(organization, actor).await;
    member.map_err(|e| match e {
        OrganizationError::NotFound => OrganizationError::MembershipNotFound,
        e => e,
    })
}

pub(crate) async fn for_activity(
    organizations: &dyn OrganizationRepository,
    activities: &dyn ActivityRepository,
    id: ActivityId,
    actor: &Actor,
) -> Result<Member, ActivityError> {
    let organization = activities.organization_of(id).await?;
    let member = organizations.member(organization, actor).await;
    member.map_err(|e| match e {
        OrganizationError::NotFound => ActivityError::NotFound,
        e => e.into(),
    })
}

pub(crate) async fn for_sign_up(
    organizations: &dyn OrganizationRepository,
    activities: &dyn ActivityRepository,
    id: SignUpId,
    actor: &Actor,
) -> Result<Member, ActivityError> {
    let organization = activities.organization_of_sign_up(id).await?;
    let member = organizations.member(organization, actor).await;
    member.map_err(|e| match e {
        OrganizationError::NotFound => ActivityError::SignUpNotFound,
        e => e.into(),
    })
}

/// The leader of an activity belongs to its organization.
pub(crate) async fn check_leader(
    organizations: &dyn OrganizationRepository,
    member: &Member,
    leader: Option<MembershipId>,
) -> Result<(), ActivityError> {
    let Some(leader) = leader else { return Ok(()) };
    match organizations.organization_of(leader).await {
        Ok(organization) if organization == member.organization => Ok(()),
        Ok(_) | Err(OrganizationError::MembershipNotFound) => Err(ActivityError::LeaderUnknown),
        Err(e) => Err(e.into()),
    }
}
