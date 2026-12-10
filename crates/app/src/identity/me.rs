//! The caller of `GET /api/me`.
use domain::{
    UserId,
    identity::{Email, IdentityError, RoleName},
};

use super::Identity;

/// What `GET /api/me` shows: the caller as stored now, not as the token
/// remembers them.
#[derive(Debug, Clone, PartialEq)]
pub struct Me {
    pub id: UserId,
    pub email: Email,
    pub roles: Vec<RoleName>,
}

impl Identity {
    /// The caller of `GET /api/me`. `None` when the user no longer exists or
    /// is disabled: a still-unexpired token must not reveal their account.
    #[tracing::instrument(name = "identity.me", skip_all, err)]
    pub async fn me(&self, user_id: UserId) -> Result<Option<Me>, IdentityError> {
        Ok(self
            .users
            .by_id(user_id)
            .await?
            .filter(|u| !u.is_disabled())
            .map(|u| Me {
                id: u.id(),
                email: u.email().clone(),
                roles: u.roles().to_vec(),
            }))
    }
}
