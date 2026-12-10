//! OAuth 2.0 `grant_type=refresh_token`, with rotation.
use domain::identity::{Consumed, IdentityError};

use super::{Identity, TokenPair, hash_token};

impl Identity {
    /// OAuth 2.0 `grant_type=refresh_token`, with rotation: every refresh
    /// token works once and is replaced by a new one.
    #[tracing::instrument(name = "identity.refresh_grant", skip_all, err)]
    pub async fn refresh_grant(&self, refresh_token: &str) -> Result<TokenPair, IdentityError> {
        let consumed = self
            .refresh
            .consume(
                &hash_token(refresh_token),
                self.clock.now().unix_timestamp(),
            )
            .await?;
        let (user_id, family) = match consumed {
            Consumed::Rotated { user_id, family } => (user_id, family),
            Consumed::Reused => {
                tracing::warn!("refresh token reuse detected; token family revoked");
                return Err(IdentityError::InvalidRefreshToken);
            }
            Consumed::Unknown => return Err(IdentityError::InvalidRefreshToken),
        };
        // Re-read the user: roles and the disabled flag are refreshed here.
        match self.users.by_id(user_id).await? {
            Some(user) if !user.is_disabled() => self.issue(&user, family).await,
            _ => {
                self.refresh.revoke_user(user_id).await?;
                Err(IdentityError::InvalidRefreshToken)
            }
        }
    }
}
