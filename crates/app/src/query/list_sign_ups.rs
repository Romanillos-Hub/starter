use std::sync::Arc;

use super::{ActivityReadModel, OrganizationReadModel};
use crate::{
    io::{ActivityView, MembershipView, SignUpView},
    membership_access,
};
use common::paginate::{Page, PageRequest};
use domain::{
    Actor,
    activity::{ActivityError, ActivityId, ActivityRepository},
    organization::OrganizationRepository,
};

pub struct ListSignUps {
    pub actor: Actor,
    /// `None`: the actor's own, whatever the organization.
    pub activity: Option<ActivityId>,
    pub page: PageRequest,
    pub with_activities: bool,
    pub with_participants: bool,
}

pub struct SignUpList {
    pub page: Page<SignUpView>,
    /// Each one once, if they were asked for. Someone who has left the
    /// organization is no longer among the participants.
    pub activities: Option<Vec<ActivityView>>,
    pub participants: Option<Vec<MembershipView>>,
}

pub struct ListSignUpsHandler {
    organizations: Arc<dyn OrganizationRepository>,
    organizations_read: Arc<dyn OrganizationReadModel>,
    activities: Arc<dyn ActivityRepository>,
    activities_read: Arc<dyn ActivityReadModel>,
}

impl ListSignUpsHandler {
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

    #[tracing::instrument(name = "query.list_sign_ups", skip_all, err(level = "debug"))]
    pub async fn handle(&self, q: ListSignUps) -> Result<SignUpList, ActivityError> {
        let page = match q.activity {
            Some(id) => {
                let member = membership_access::for_activity(
                    &*self.organizations,
                    &*self.activities,
                    id,
                    &q.actor,
                )
                .await?;
                // A draft's sign-ups are as hidden as the draft.
                self.activities_read.activity(&member, id).await?;
                self.activities_read
                    .sign_ups_for(&member, id, q.page)
                    .await?
            }
            None => self.activities_read.sign_ups_of(&q.actor, q.page).await?,
        };
        let activities = if q.with_activities {
            let mut ids: Vec<_> = page.items.iter().map(|s| s.activity_id).collect();
            ids.sort_unstable();
            ids.dedup();
            Some(self.activities_read.activities_by_id(&ids).await?)
        } else {
            None
        };
        let participants = if q.with_participants {
            let mut ids: Vec<_> = page.items.iter().map(|s| s.participant_id).collect();
            ids.sort_unstable();
            ids.dedup();
            Some(self.organizations_read.memberships_by_id(&ids).await?)
        } else {
            None
        };
        Ok(SignUpList {
            page,
            activities,
            participants,
        })
    }
}
