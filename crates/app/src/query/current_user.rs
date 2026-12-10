use std::sync::Arc;

use crate::dto::Me;
use domain::{
    UserId,
    identity::{IdentityError, UserStore},
};

/// The caller of `GET /api/me`.
pub struct CurrentUser {
    pub user_id: UserId,
}

pub struct CurrentUserHandler {
    users: Arc<dyn UserStore>,
}

impl CurrentUserHandler {
    pub fn new(users: Arc<dyn UserStore>) -> Self {
        Self { users }
    }

    /// `None` when the user no longer exists or is disabled: a
    /// still-unexpired token must not reveal their account.
    #[tracing::instrument(name = "query.current_user", skip_all, err)]
    pub async fn handle(&self, q: CurrentUser) -> Result<Option<Me>, IdentityError> {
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
