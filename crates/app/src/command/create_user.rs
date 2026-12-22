use std::sync::Arc;

use crate::password_hasher::{PasswordHasher, hash_off_thread};
use domain::{
    UserId,
    identity::{Email, IdentityError, Locale, PlainPassword, RoleName, User, UserStore},
};

/// Admin operation. There is no self-service sign-up yet; call it from a CLI
/// subcommand or a startup bootstrap.
pub struct CreateUser {
    pub id: UserId,
    pub email: Email,
    /// From the admin's form or the service's `DEFAULT_LOCALE`.
    pub locale: Locale,
    pub password: PlainPassword,
    pub roles: Vec<RoleName>,
}

#[derive(Clone)]
pub struct CreateUserHandler {
    users: Arc<dyn UserStore>,
    hasher: Arc<dyn PasswordHasher>,
}

impl CreateUserHandler {
    pub fn new(users: Arc<dyn UserStore>, hasher: Arc<dyn PasswordHasher>) -> Self {
        Self { users, hasher }
    }

    #[tracing::instrument(name = "command.create_user", skip_all, err(level = "debug"),
        fields(user_id = %cmd.id))]
    pub async fn handle(&self, cmd: CreateUser) -> Result<(), IdentityError> {
        let hash = hash_off_thread(&self.hasher, cmd.password).await?;
        self.users
            .create(&User::new(cmd.id, cmd.email, cmd.locale, hash, cmd.roles))
            .await
    }
}
