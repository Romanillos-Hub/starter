use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    activity::{Activity, ActivityError, ActivityId, ActivityRepository},
    organization::OrganizationRepository,
};

/// Let the members see it and sign up.
pub struct PublishActivity {
    pub activity_id: ActivityId,
    pub actor: Actor,
}

pub struct PublishActivityHandler {
    organizations: Arc<dyn OrganizationRepository>,
    activities: Arc<dyn ActivityRepository>,
    clock: Arc<dyn Clock>,
}

impl PublishActivityHandler {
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
    #[tracing::instrument(name = "command.publish_activity", skip_all, err(level = "debug"),
        fields(activity_id = %cmd.activity_id))]
    pub async fn handle(&self, cmd: PublishActivity) -> Result<Activity, ActivityError> {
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
                Box::new(move |activity| activity.publish(&member, now)),
            )
            .await
    }
}
