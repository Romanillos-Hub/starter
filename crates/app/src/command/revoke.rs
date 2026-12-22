use std::sync::Arc;

use crate::token_issuer::hash_token;
use domain::identity::{IdentityError, RefreshStore};

/// Sign-out, `POST /oauth/revoke` (RFC 7009): the refresh token and every
/// token descended from the same login stop working. Other logins (another
/// device) are untouched. Unknown, expired and already revoked tokens are not
/// an error (RFC 7009 section 2.2), so the answer gives away nothing about
/// the token. Access tokens already issued stay valid until they expire (at
/// most `access_ttl_secs`): APIs verify them offline and never ask identity.
pub struct Revoke {
    pub refresh_token: String,
}

pub struct RevokeHandler {
    refresh: Arc<dyn RefreshStore>,
}

impl RevokeHandler {
    pub fn new(refresh: Arc<dyn RefreshStore>) -> Self {
        Self { refresh }
    }

    #[tracing::instrument(name = "command.revoke", skip_all, err(level = "debug"))]
    pub async fn handle(&self, cmd: Revoke) -> Result<(), IdentityError> {
        self.refresh
            .revoke_family(&hash_token(&cmd.refresh_token))
            .await
    }
}
