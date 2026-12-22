use std::sync::Arc;

use uuid::Uuid;

use crate::{
    password_hasher::{PasswordHasher, verify_off_thread},
    token_issuer::{TokenIssuer, TokenPair},
};
use domain::identity::{Email, IdentityError, UserStore};

/// OAuth 2.0 `grant_type=password`.
pub struct PasswordGrant {
    pub username: String,
    pub password: String,
}

pub struct PasswordGrantHandler {
    users: Arc<dyn UserStore>,
    hasher: Arc<dyn PasswordHasher>,
    issuer: Arc<TokenIssuer>,
    /// Hash of a throwaway password, verified against when the email is
    /// unknown so that "no such user" takes as long as "wrong password".
    decoy_hash: String,
}

impl PasswordGrantHandler {
    pub(crate) fn new(
        users: Arc<dyn UserStore>,
        hasher: Arc<dyn PasswordHasher>,
        issuer: Arc<TokenIssuer>,
    ) -> Self {
        let decoy_hash = hasher.hash("decoy password, never a real credential");
        Self {
            users,
            hasher,
            issuer,
            decoy_hash,
        }
    }

    /// Returns the tokens it issues: the one kind of command that answers
    /// with data, because the tokens exist only in that answer (the store
    /// keeps hashes).
    #[tracing::instrument(name = "command.password_grant", skip_all, err(level = "debug"))]
    pub async fn handle(&self, cmd: PasswordGrant) -> Result<TokenPair, IdentityError> {
        // An unparseable email is simply an unknown user.
        let user = match Email::parse(&cmd.username) {
            Ok(email) => self.users.by_email(&email).await?,
            Err(_) => None,
        };
        let hash = user
            .as_ref()
            .map_or(self.decoy_hash.clone(), |u| u.password_hash().to_owned());
        let matches = verify_off_thread(&self.hasher, cmd.password, hash).await?;

        match user {
            Some(user) if matches && !user.is_disabled() => {
                self.issuer.issue(&user, Uuid::now_v7()).await // a new login starts a new family
            }
            _ => Err(IdentityError::InvalidCredentials),
        }
    }
}
