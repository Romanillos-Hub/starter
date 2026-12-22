use std::sync::Arc;

use super::{ActivityReadModel, ActivitySort, OrganizationReadModel};
use crate::io::{ActivityView, MembershipView};
use common::paginate::{Page, SortedCursor, SortedRequest};
use domain::{
    Actor,
    activity::{ActivityError, ActivityState},
    organization::{OrganizationId, OrganizationRepository},
};

pub struct ListActivities {
    pub organization: OrganizationId,
    pub actor: Actor,
    pub state: Option<ActivityState>,
    pub page: SortedRequest<ActivitySort>,
    pub with_leaders: bool,
}

pub struct ActivityList {
    pub page: Page<ActivityView, SortedCursor>,
    /// Each leader once, if they were asked for.
    pub leaders: Option<Vec<MembershipView>>,
}

pub struct ListActivitiesHandler {
    organizations: Arc<dyn OrganizationRepository>,
    organizations_read: Arc<dyn OrganizationReadModel>,
    activities_read: Arc<dyn ActivityReadModel>,
}

impl ListActivitiesHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        organizations_read: Arc<dyn OrganizationReadModel>,
        activities_read: Arc<dyn ActivityReadModel>,
    ) -> Self {
        Self {
            organizations,
            organizations_read,
            activities_read,
        }
    }

    #[tracing::instrument(name = "query.list_activities", skip_all, err(level = "debug"))]
    pub async fn handle(&self, q: ListActivities) -> Result<ActivityList, ActivityError> {
        let member = self.organizations.member(q.organization, &q.actor).await?;
        let page = self
            .activities_read
            .activities(&member, q.state, &q.page)
            .await?;
        let leaders = if q.with_leaders {
            // One more query for the whole page, never one per row.
            let mut ids: Vec<_> = page.items.iter().filter_map(|a| a.leader_id).collect();
            ids.sort_unstable();
            ids.dedup();
            Some(self.organizations_read.memberships_by_id(&ids).await?)
        } else {
            None
        };
        Ok(ActivityList { page, leaders })
    }
}
