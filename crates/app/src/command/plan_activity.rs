use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    activity::{Activity, ActivityError, ActivityId, ActivityRepository, NewActivity},
    organization::{OrganizationId, OrganizationRepository},
};

pub struct PlanActivity {
    pub activity_id: ActivityId,
    pub actor: Actor,
    pub organization: OrganizationId,
    pub activity: NewActivity,
}

pub struct PlanActivityHandler {
    organizations: Arc<dyn OrganizationRepository>,
    activities: Arc<dyn ActivityRepository>,
    clock: Arc<dyn Clock>,
}

impl PlanActivityHandler {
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

    /// Answers the activity as saved: a draft.
    #[tracing::instrument(name = "command.plan_activity", skip_all, err(level = "debug"),
        fields(activity_id = %cmd.activity_id))]
    pub async fn handle(&self, cmd: PlanActivity) -> Result<Activity, ActivityError> {
        let member = self
            .organizations
            .member(cmd.organization, &cmd.actor)
            .await?;
        membership_access::check_leader(&*self.organizations, &member, cmd.activity.leader).await?;
        let (activity, events) =
            Activity::plan(cmd.activity_id, &member, cmd.activity, self.clock.now())?;
        self.activities.add(&activity, &events).await?;
        Ok(activity)
    }
}
