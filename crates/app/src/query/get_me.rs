use std::sync::Arc;

use crate::io::Me;
use domain::{
    UserId,
    identity::{IdentityError, UserStore},
};

/// The caller of `GET /api/me`.
pub struct GetMe {
    pub user_id: UserId,
}

pub struct GetMeHandler {
    users: Arc<dyn UserStore>,
}

impl GetMeHandler {
    pub fn new(users: Arc<dyn UserStore>) -> Self {
        Self { users }
    }

    /// `None` when the user no longer exists or is disabled: a
    /// still-unexpired token must not reveal their account.
    #[tracing::instrument(name = "query.get_me", skip_all, err(level = "debug"))]
    pub async fn handle(&self, q: GetMe) -> Result<Option<Me>, IdentityError> {
        Ok(self
            .users
            .by_id(q.user_id)
            .await?
            .filter(|u| !u.is_disabled())
            .map(|u| Me {
                id: u.id(),
                email: u.email().clone(),
                roles: u.roles().to_vec(),
            }))
    }
}
