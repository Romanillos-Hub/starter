//! Create a user (admin operation).
use domain::{
    UserId,
    identity::{Email, IdentityError, Locale, PlainPassword, RoleName, User},
};

use super::Identity;

pub struct CreateUser {
    pub id: UserId,
    pub email: Email,
    /// From the admin's form or the service's `DEFAULT_LOCALE`.
    pub locale: Locale,
    pub password: PlainPassword,
    pub roles: Vec<RoleName>,
}

impl Identity {
    /// Admin operation. There is no self-service sign-up yet; call this from
    /// a CLI subcommand or a startup bootstrap.
    #[tracing::instrument(name = "identity.create_user", skip_all, err, fields(user_id = %cmd.id.as_uuid()))]
    pub async fn create_user(&self, cmd: CreateUser) -> Result<(), IdentityError> {
        let hash = self.hash_off_thread(cmd.password).await?;
        self.users
            .create(&User::new(cmd.id, cmd.email, cmd.locale, hash, cmd.roles))
            .await
    }
}
