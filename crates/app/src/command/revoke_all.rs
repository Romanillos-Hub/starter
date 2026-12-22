use std::sync::Arc;

use domain::{
    UserId,
    identity::{IdentityError, RefreshStore},
};

/// Log a user out everywhere. Access tokens already issued stay valid until
/// they expire; that is the trade-off of offline-verifiable JWTs.
pub struct RevokeAll {
    pub user_id: UserId,
}

pub struct RevokeAllHandler {
    refresh: Arc<dyn RefreshStore>,
}

impl RevokeAllHandler {
    pub fn new(refresh: Arc<dyn RefreshStore>) -> Self {
        Self { refresh }
    }

    #[tracing::instrument(name = "command.revoke_all", skip_all, err(level = "debug"),
        fields(user_id = %cmd.user_id))]
    pub async fn handle(&self, cmd: RevokeAll) -> Result<(), IdentityError> {
        self.refresh.revoke_user(cmd.user_id).await
    }
}
