//! Log a user out everywhere.
use domain::{UserId, identity::IdentityError};

use super::Identity;

impl Identity {
    /// Log out everywhere. Access tokens already issued stay valid until
    /// they expire; that is the trade-off of offline-verifiable JWTs.
    pub async fn revoke_all(&self, user_id: UserId) -> Result<(), IdentityError> {
        self.refresh.revoke_user(user_id).await
    }
}
