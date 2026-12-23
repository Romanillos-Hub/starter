use std::sync::Arc;

use crate::token_issuer::{TokenIssuer, TokenPair, hash_token};
use common::clock::Clock;
use domain::identity::{Consumed, IdentityError, RefreshStore, UserStore};

/// OAuth 2.0 `grant_type=refresh_token`, with rotation: every refresh token
/// works once and is replaced by a new one.
pub struct RefreshGrant {
    pub refresh_token: String,
}

pub struct RefreshGrantHandler {
    users: Arc<dyn UserStore>,
    refresh: Arc<dyn RefreshStore>,
    clock: Arc<dyn Clock>,
    issuer: Arc<TokenIssuer>,
}

impl RefreshGrantHandler {
    pub(crate) fn new(
        users: Arc<dyn UserStore>,
        refresh: Arc<dyn RefreshStore>,
        clock: Arc<dyn Clock>,
        issuer: Arc<TokenIssuer>,
    ) -> Self {
        Self {
            users,
            refresh,
            clock,
            issuer,
        }
    }

    /// Returns the tokens it issues, like `PasswordGrantHandler`.
    #[tracing::instrument(name = "command.refresh_grant", skip_all, err(level = "debug"))]
    pub async fn handle(&self, cmd: RefreshGrant) -> Result<TokenPair, IdentityError> {
        // Stored in the same step that uses the old one, so that a reuse seen
        // at the same time revokes it too.
        let (refresh_token, next) = self.issuer.new_refresh_token();
        let consumed = self
            .refresh
            .rotate(
                &hash_token(&cmd.refresh_token),
                &next,
                self.clock.now().unix_timestamp(),
            )
            .await?;
        let user_id = match consumed {
            Consumed::Rotated { user_id, .. } => user_id,
            Consumed::Reused => {
                tracing::warn!("refresh token reuse detected; token family revoked");
                return Err(IdentityError::InvalidRefreshToken);
            }
            Consumed::Unknown => return Err(IdentityError::InvalidRefreshToken),
        };
        // Re-read the user: roles and the disabled flag are refreshed here.
        match self.users.by_id(user_id).await? {
            Some(user) if !user.is_disabled() => self.issuer.pair(&user, refresh_token),
            _ => {
                self.refresh.revoke_user(user_id).await?;
                Err(IdentityError::InvalidRefreshToken)
            }
        }
    }
}
