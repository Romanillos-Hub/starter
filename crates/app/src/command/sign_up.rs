use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    activity::{self, ActivityError, ActivityId, ActivityRepository, SignUpId},
    organization::OrganizationRepository,
};

/// Take a place in an activity, for oneself.
pub struct SignUp {
    pub sign_up_id: SignUpId,
    pub actor: Actor,
    pub activity: ActivityId,
}

pub struct SignUpHandler {
    organizations: Arc<dyn OrganizationRepository>,
    activities: Arc<dyn ActivityRepository>,
    clock: Arc<dyn Clock>,
}

impl SignUpHandler {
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

    /// Answers the sign-up as saved.
    #[tracing::instrument(name = "command.sign_up", skip_all, err(level = "debug"),
        fields(sign_up_id = %cmd.sign_up_id))]
    pub async fn handle(&self, cmd: SignUp) -> Result<activity::SignUp, ActivityError> {
        let now = self.clock.now();
        let member = membership_access::for_activity(
            &*self.organizations,
            &*self.activities,
            cmd.activity,
            &cmd.actor,
        )
        .await?;
        self.activities
            .sign_up(
                &member,
                cmd.activity,
                Box::new(move |activity| {
                    activity::SignUp::request(cmd.sign_up_id, &member, activity, now)
                }),
            )
            .await
    }
}
