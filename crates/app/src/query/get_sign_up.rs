use std::sync::Arc;

use super::ActivityReadModel;
use crate::{io::SignUpView, membership_access};
use domain::{
    Actor,
    activity::{ActivityError, ActivityRepository, SignUpId},
    organization::OrganizationRepository,
};

pub struct GetSignUp {
    pub sign_up_id: SignUpId,
    pub actor: Actor,
}

pub struct GetSignUpHandler {
    organizations: Arc<dyn OrganizationRepository>,
    activities: Arc<dyn ActivityRepository>,
    activities_read: Arc<dyn ActivityReadModel>,
}

impl GetSignUpHandler {
    pub fn new(
        organizations: Arc<dyn OrganizationRepository>,
        activities: Arc<dyn ActivityRepository>,
        activities_read: Arc<dyn ActivityReadModel>,
    ) -> Self {
        Self {
            organizations,
            activities,
            activities_read,
        }
    }

    #[tracing::instrument(name = "query.get_sign_up", skip_all, err(level = "debug"),
        fields(sign_up_id = %q.sign_up_id))]
    pub async fn handle(&self, q: GetSignUp) -> Result<SignUpView, ActivityError> {
        let id = q.sign_up_id;
        let member =
            membership_access::for_sign_up(&*self.organizations, &*self.activities, id, &q.actor)
                .await?;
        self.activities_read.sign_up(&member, id).await
    }
}
