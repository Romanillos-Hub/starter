//! Sign-out (`POST /oauth/revoke`, RFC 7009).
use domain::identity::IdentityError;

use super::{Identity, hash_token};

impl Identity {
    /// Sign-out, `POST /oauth/revoke` (RFC 7009): the refresh token and
    /// every token descended from the same login stop working. Other logins
    /// (another device) are untouched. Unknown, expired and already revoked
    /// tokens are not an error (RFC 7009 section 2.2), so the answer gives
    /// away nothing about the token. Access tokens already issued stay valid
    /// until they expire (at most `access_ttl_secs`): APIs verify them
    /// offline and never ask this context.
    #[tracing::instrument(name = "identity.revoke", skip_all, err)]
    pub async fn revoke(&self, refresh_token: &str) -> Result<(), IdentityError> {
        self.refresh.revoke_family(&hash_token(refresh_token)).await
    }
}
