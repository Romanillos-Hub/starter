use std::sync::Arc;

use crate::{Clock, membership_access};
use domain::{
    Actor,
    activity::{ActivityError, ActivityRepository, SignUp, SignUpId},
    organization::OrganizationRepository,
};

/// Give a place up, or take it from someone as a manager.
pub struct CancelSignUp {
    pub sign_up_id: SignUpId,
    pub actor: Actor,
}

pub struct CancelSignUpHandler {
    organizations: Arc<dyn OrganizationRepository>,
    activities: Arc<dyn ActivityRepository>,
    clock: Arc<dyn Clock>,
}

impl CancelSignUpHandler {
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
    #[tracing::instrument(name = "command.cancel_sign_up", skip_all, err(level = "debug"),
        fields(sign_up_id = %cmd.sign_up_id))]
    pub async fn handle(&self, cmd: CancelSignUp) -> Result<SignUp, ActivityError> {
        let now = self.clock.now();
        let id = cmd.sign_up_id;
        let member =
            membership_access::for_sign_up(&*self.organizations, &*self.activities, id, &cmd.actor)
                .await?;
        self.activities
            .update_sign_up(
                &member,
                id,
                Box::new(move |sign_up, activity| sign_up.cancel(&member, activity, now)),
            )
            .await
    }
}
