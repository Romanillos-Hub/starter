use std::sync::Arc;

use super::{ActivityReadModel, OrganizationReadModel};
use crate::{
    io::{ActivityView, MembershipView},
    membership_access,
};
use domain::{
    Actor,
    activity::{ActivityError, ActivityId, ActivityRepository},
    organization::OrganizationRepository,
};

pub struct GetActivity {
    pub activity_id: ActivityId,
    pub actor: Actor,
    pub with_leader: bool,
}

pub struct ActivityDetail {
    pub activity: ActivityView,
    /// The leader, if it was asked for: none or one.
    pub leader: Option<Vec<MembershipView>>,
}

pub struct GetActivityHandler {
    organizations: Arc<dyn OrganizationRepository>,
    organizations_read: Arc<dyn OrganizationReadModel>,
    activities: Arc<dyn ActivityRepository>,
    activities_read: Arc<dyn ActivityReadModel>,
}

impl GetActivityHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        organizations_read: Arc<dyn OrganizationReadModel>,
        activities: Arc<dyn ActivityRepository>,
        activities_read: Arc<dyn ActivityReadModel>,
    ) -> Self {
        Self {
            organizations,
            organizations_read,
            activities,
            activities_read,
        }
    }

    #[tracing::instrument(name = "query.get_activity", skip_all, err(level = "debug"),
        fields(activity_id = %q.activity_id))]
    pub async fn handle(&self, q: GetActivity) -> Result<ActivityDetail, ActivityError> {
        let id = q.activity_id;
        let member =
            membership_access::for_activity(&*self.organizations, &*self.activities, id, &q.actor)
                .await?;
        let activity = self.activities_read.activity(&member, id).await?;
        let leader = if q.with_leader {
            let ids = activity.leader_id.as_slice();
            Some(self.organizations_read.memberships_by_id(ids).await?)
        } else {
            None
        };
        Ok(ActivityDetail { activity, leader })
    }
}
