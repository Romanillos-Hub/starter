//! When someone leaves an organization, what they had in it is released.
use std::sync::Arc;

use app::command::{ReleaseMember, ReleaseMemberHandler};
use common::messaging::{Envelope, EventHandler, HandlerError};
use domain::{
    DomainError, ErrorKind, UserId,
    organization::{MembershipId, OrganizationEvent, OrganizationId},
};
use serde::Deserialize;

/// Cancels their sign-ups for what is still to come, so the places are free
/// again, and takes them off the activities they lead. The membership is
/// gone first, in its own transaction; this follows, at least once.
pub struct ReleaseFormerMember {
    release_member: Arc<ReleaseMemberHandler>,
}

impl ReleaseFormerMember {
    pub fn new(release_member: Arc<ReleaseMemberHandler>) -> Self {
        Self { release_member }
    }
}

/// The handler's OWN view of the payload, with only the fields it reads.
#[derive(Deserialize)]
struct Removed {
    #[serde(rename = "organization_id")]
    organization: OrganizationId,
    #[serde(rename = "membership_id")]
    membership: MembershipId,
    #[serde(rename = "removed_by")]
    by: UserId,
}

#[async_trait::async_trait]
impl EventHandler for ReleaseFormerMember {
    fn name(&self) -> &'static str {
        "activities.release_former_member"
    }

    fn events(&self) -> &'static [&'static str] {
        &[OrganizationEvent::MEMBER_REMOVED]
    }

    async fn handle(&self, envelope: &Envelope) -> Result<(), HandlerError> {
        let removed: Removed = envelope.decode()?;
        let cmd = ReleaseMember {
            organization: removed.organization,
            membership: removed.membership,
            removed_by: removed.by,
        };
        self.release_member
            .handle(cmd)
            .await
            .map_err(|e| match e.kind() {
                ErrorKind::Internal => HandlerError::Transient(e.into()),
                _ => HandlerError::Permanent(e.into()),
            })
    }
}
