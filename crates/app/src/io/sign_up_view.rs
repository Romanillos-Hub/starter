use domain::{
    activity::{ActivityId, SignUp, SignUpId, SignUpState},
    organization::MembershipId,
};
use time::OffsetDateTime;

/// A sign-up as the queries return it.
#[derive(Debug, Clone, PartialEq)]
pub struct SignUpView {
    pub id: SignUpId,
    pub activity_id: ActivityId,
    pub participant_id: MembershipId,
    pub state: SignUpState,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl From<&SignUp> for SignUpView {
    fn from(sign_up: &SignUp) -> Self {
        Self {
            id: sign_up.id,
            activity_id: sign_up.activity,
            participant_id: sign_up.participant,
            state: sign_up.state,
            created_at: sign_up.created_at,
            updated_at: sign_up.updated_at,
        }
    }
}
