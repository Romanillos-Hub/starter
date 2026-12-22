use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    activity::{Activity, ActivityError, ActivityId, ActivityRepository, CancellationReason},
    organization::OrganizationRepository,
};

pub struct CancelActivity {
    pub activity_id: ActivityId,
    pub actor: Actor,
    pub reason: CancellationReason,
}

pub struct CancelActivityHandler {
    organizations: Arc<dyn OrganizationRepository>,
    activities: Arc<dyn ActivityRepository>,
    clock: Arc<dyn Clock>,
}

impl CancelActivityHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        activities: Arc<dyn ActivityRepository>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            organizations,
            activities,
            clock,
        }
    }

    /// Answers the activity as saved.
    #[tracing::instrument(name = "command.cancel_activity", skip_all, err(level = "debug"),
        fields(activity_id = %cmd.activity_id))]
    pub async fn handle(&self, cmd: CancelActivity) -> Result<Activity, ActivityError> {
        let now = self.clock.now();
        let id = cmd.activity_id;
        let member = membership_access::for_activity(
            &*self.organizations,
            &*self.activities,
            id,
            &cmd.actor,
        )
        .await?;
        self.activities
            .update(
                &member,
                id,
                Box::new(move |activity| activity.cancel(&member, cmd.reason, now)),
            )
            .await
    }
}
