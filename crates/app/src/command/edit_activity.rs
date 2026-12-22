use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    activity::{Activity, ActivityChanges, ActivityError, ActivityId, ActivityRepository},
    organization::OrganizationRepository,
};

pub struct EditActivity {
    pub activity_id: ActivityId,
    pub actor: Actor,
    pub changes: ActivityChanges,
}

pub struct EditActivityHandler {
    organizations: Arc<dyn OrganizationRepository>,
    activities: Arc<dyn ActivityRepository>,
    clock: Arc<dyn Clock>,
}

impl EditActivityHandler {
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
    #[tracing::instrument(name = "command.edit_activity", skip_all, err(level = "debug"),
        fields(activity_id = %cmd.activity_id))]
    pub async fn handle(&self, cmd: EditActivity) -> Result<Activity, ActivityError> {
        let now = self.clock.now();
        let id = cmd.activity_id;
        let member = membership_access::for_activity(
            &*self.organizations,
            &*self.activities,
            id,
            &cmd.actor,
        )
        .await?;
        let leader = cmd.changes.leader.flatten();
        membership_access::check_leader(&*self.organizations, &member, leader).await?;
        self.activities
            .update(
                &member,
                id,
                Box::new(move |activity| activity.edit(&member, cmd.changes, now)),
            )
            .await
    }
}
