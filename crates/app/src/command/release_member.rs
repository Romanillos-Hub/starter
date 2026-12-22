use std::sync::Arc;

use crate::Clock;
use domain::{
    UserId,
    activity::{ActivityChanges, ActivityError, ActivityRepository},
    organization::{Member, MemberRole, MembershipId, OrganizationId},
};

/// Someone left an organization: cancel their sign-ups for what is still to
/// come and take them off the activities they lead. Running it twice does
/// nothing the second time.
pub struct ReleaseMember {
    pub organization: OrganizationId,
    pub membership: MembershipId,
    /// On whose behalf: whoever removed them.
    pub removed_by: UserId,
}

pub struct ReleaseMemberHandler {
    activities: Arc<dyn ActivityRepository>,
    clock: Arc<dyn Clock>,
}

impl ReleaseMemberHandler {
    pub fn new(activities: Arc<dyn ActivityRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { activities, clock }
    }

    #[tracing::instrument(name = "command.release_member", skip_all, err(level = "debug"),
        fields(membership = %cmd.membership))]
    pub async fn handle(&self, cmd: ReleaseMember) -> Result<(), ActivityError> {
        let now = self.clock.now();
        // Whoever removed them may have left since: what they decided stands.
        let by = Member {
            user: cmd.removed_by,
            organization: cmd.organization,
            role: MemberRole::Manager,
            membership: None,
        };
        let held = self.activities.held_by(cmd.membership, now).await?;
        for id in held.sign_ups {
            let cancelled = self
                .activities
                .update_sign_up(
                    &by,
                    id,
                    Box::new(move |sign_up, activity| sign_up.cancel(&by, activity, now)),
                )
                .await;
            match cancelled {
                Ok(_) | Err(ActivityError::SignUpCancelled) => {}
                Err(e) => return Err(e),
            }
        }
        for id in held.leads {
            let leaving = cmd.membership;
            let left = self
                .activities
                .update(
                    &by,
                    id,
                    Box::new(move |activity| {
                        if activity.leader() != Some(leaving) {
                            return Ok(Vec::new());
                        }
                        let without = ActivityChanges {
                            leader: Some(None),
                            ..ActivityChanges::default()
                        };
                        activity.edit(&by, without, now)
                    }),
                )
                .await;
            match left {
                Ok(_) | Err(ActivityError::Cancelled) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}
