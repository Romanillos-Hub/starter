//! How activities and sign-ups are stored: the trait every backend
//! implements (adapter crate), held to one contract suite. Each method takes
//! a `Member` and reaches only their organization.
use time::OffsetDateTime;

use super::{Activity, ActivityError, ActivityEvent, ActivityId, SignUp, SignUpId};
use crate::organization::{Member, MembershipId, OrganizationId};

type Changed = Result<Vec<ActivityEvent>, ActivityError>;

/// Synchronous on purpose, like every closure here: it runs while the
/// database transaction is open, so it must not do I/O.
pub type ActivityUpdateFn<'a> = Box<dyn FnOnce(&mut Activity) -> Changed + Send + 'a>;

/// Makes a sign-up, which takes a place of the activity.
pub type SignUpFn<'a> = Box<
    dyn FnOnce(&mut Activity) -> Result<(SignUp, Vec<ActivityEvent>), ActivityError> + Send + 'a,
>;

/// Changes a sign-up together with the activity it is for.
pub type SignUpUpdateFn<'a> = Box<dyn FnOnce(&mut SignUp, &mut Activity) -> Changed + Send + 'a>;

/// What someone has in an organization that they cannot keep when they leave.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// Activities that are not cancelled and have them as the leader.
    pub leads: Vec<ActivityId>,
    /// Their confirmed sign-ups for what has not started.
    pub sign_ups: Vec<SignUpId>,
}

#[async_trait::async_trait]
pub trait ActivityRepository: Send + Sync {
    /// `AlreadyExists` if the id is taken.
    async fn add(&self, activity: &Activity, events: &[ActivityEvent])
    -> Result<(), ActivityError>;

    /// Which organization an activity is of, to ask for the `Member` with.
    async fn organization_of(&self, id: ActivityId) -> Result<OrganizationId, ActivityError>;

    /// In ONE transaction: lock + load, check that `member` may see it, run
    /// `f`, save and append the events. Answers the activity as saved.
    async fn update(
        &self,
        member: &Member,
        id: ActivityId,
        f: ActivityUpdateFn<'_>,
    ) -> Result<Activity, ActivityError>;

    /// In ONE transaction, with the activity locked: run `f`, store the
    /// sign-up, the activity's places and the events. `AlreadySignedUp` if
    /// the person has a confirmed one, `SignUpAlreadyExists` if the id is
    /// taken.
    async fn sign_up(
        &self,
        member: &Member,
        id: ActivityId,
        f: SignUpFn<'_>,
    ) -> Result<SignUp, ActivityError>;

    async fn organization_of_sign_up(&self, id: SignUpId) -> Result<OrganizationId, ActivityError>;

    /// As `update`, with the activity locked too.
    async fn update_sign_up(
        &self,
        member: &Member,
        id: SignUpId,
        f: SignUpUpdateFn<'_>,
    ) -> Result<SignUp, ActivityError>;

    async fn held_by(
        &self,
        membership: MembershipId,
        now: OffsetDateTime,
    ) -> Result<Held, ActivityError>;
}
