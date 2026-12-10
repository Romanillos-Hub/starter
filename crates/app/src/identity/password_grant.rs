//! OAuth 2.0 `grant_type=password`.
use domain::identity::{Email, IdentityError};
use uuid::Uuid;

use super::{Identity, TokenPair};

impl Identity {
    /// OAuth 2.0 `grant_type=password`.
    #[tracing::instrument(name = "identity.password_grant", skip_all, err)]
    pub async fn password_grant(
        &self,
        username: &str,
        password: String,
    ) -> Result<TokenPair, IdentityError> {
        // An unparseable email is simply an unknown user.
        let user = match Email::parse(username) {
            Ok(email) => self.users.by_email(&email).await?,
            Err(_) => None,
        };
        let hash = user
            .as_ref()
            .map_or(self.decoy_hash.clone(), |u| u.password_hash().to_owned());
        let matches = self.verify_off_thread(password, hash).await?;

        match user {
            Some(user) if matches && !user.is_disabled() => {
                self.issue(&user, Uuid::now_v7()).await // a new login starts a new family
            }
            _ => Err(IdentityError::InvalidCredentials),
        }
    }
}
