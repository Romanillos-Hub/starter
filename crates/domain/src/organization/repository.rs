//! How organizations and memberships are stored: the trait every backend
//! implements (adapter crate), held to one contract suite.
use super::{
    Member, Membership, MembershipId, Organization, OrganizationError, OrganizationEvent,
    OrganizationId,
};
use crate::Actor;

type Changed = Result<Vec<OrganizationEvent>, OrganizationError>;

/// Synchronous on purpose, like every closure here: it runs while the
/// database transaction is open, so it must not do I/O.
pub type OrganizationUpdateFn<'a> = Box<dyn FnOnce(&mut Organization) -> Changed + Send + 'a>;

/// Also told whether anyone ELSE manages the organization.
pub type MembershipUpdateFn<'a> = Box<dyn FnOnce(&mut Membership, bool) -> Changed + Send + 'a>;

/// As `MembershipUpdateFn`, for the membership about to be removed.
pub type MembershipRemoveFn<'a> = Box<dyn FnOnce(&Membership, bool) -> Changed + Send + 'a>;

#[async_trait::async_trait]
pub trait OrganizationRepository: Send + Sync {
    /// Store a new organization, its first manager and the events, or
    /// nothing. `AlreadyExists` if the id is taken.
    async fn add(
        &self,
        organization: &Organization,
        manager: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError>;

    /// The actor as a member of the organization: the one door to what
    /// belongs to it. `NotFound` if it does not exist or they are not in it;
    /// an administrator of the installation manages every organization.
    async fn member(&self, id: OrganizationId, actor: &Actor) -> Result<Member, OrganizationError>;

    /// In ONE transaction: lock + load, run `f`, save and append the events.
    /// Answers the organization exactly as saved.
    async fn update(
        &self,
        member: &Member,
        f: OrganizationUpdateFn<'_>,
    ) -> Result<Organization, OrganizationError>;

    /// `AlreadyMember` if the person is in the organization,
    /// `MembershipAlreadyExists` if the id is taken.
    async fn add_membership(
        &self,
        membership: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError>;

    /// Which organization a membership is of, to ask for the `Member` with.
    async fn organization_of(&self, id: MembershipId) -> Result<OrganizationId, OrganizationError>;

    /// As `update`. The lock is on the whole organization, so two managers
    /// who step down at the same moment cannot both be told that the other
    /// one stays.
    async fn update_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipUpdateFn<'_>,
    ) -> Result<Membership, OrganizationError>;

    /// Under the same lock.
    async fn remove_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipRemoveFn<'_>,
    ) -> Result<(), OrganizationError>;
}
