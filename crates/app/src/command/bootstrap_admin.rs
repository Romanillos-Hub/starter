use std::sync::Arc;

use super::{CreateUser, CreateUserHandler};
use domain::{
    UserId,
    identity::{Email, IdentityError, Locale, PlainPassword, RoleName, UserStore},
};

/// The role `bootstrap_admin` grants. What it permits is each context's
/// decision; by hub convention `admin` may see and change everything.
pub const ADMIN_ROLE: &str = "admin";

/// Startup bootstrap of the first administrator (`BOOTSTRAP_ADMIN_EMAIL`,
/// `BOOTSTRAP_ADMIN_PASSWORD`; the service's config reads them).
pub struct BootstrapAdmin {
    pub email: Email,
    pub password: PlainPassword,
    /// The service's `DEFAULT_LOCALE`.
    pub locale: Locale,
}

pub struct BootstrapAdminHandler {
    users: Arc<dyn UserStore>,
    create_user: CreateUserHandler,
}

impl BootstrapAdminHandler {
    pub fn new(users: Arc<dyn UserStore>, create_user: CreateUserHandler) -> Self {
        Self { users, create_user }
    }

    /// Create the first administrator, if no user has that email yet.
    /// Idempotent: an existing user (admin or not) is left exactly as it is,
    /// and its password is never reset. Returns whether a user was created
    /// (the one thing this command tells: the caller logs it).
    #[tracing::instrument(name = "command.bootstrap_admin", skip_all, err(level = "debug"))]
    pub async fn handle(&self, cmd: BootstrapAdmin) -> Result<bool, IdentityError> {
        if self.users.by_email(&cmd.email).await?.is_some() {
            return Ok(false);
        }
        let id = UserId::generate();
        let created = self
            .create_user
            .handle(CreateUser {
                id,
                email: cmd.email,
                locale: cmd.locale,
                password: cmd.password,
                roles: vec![RoleName::parse(ADMIN_ROLE)?],
            })
            .await;
        match created {
            Ok(()) => {
                // Never the password, and not the email either: logs travel.
                tracing::warn!(
                    user_id = %id,
                    "created the bootstrap admin user from BOOTSTRAP_ADMIN_EMAIL; \
                     its password cannot be changed yet, so keep it safe. Both \
                     BOOTSTRAP_ADMIN_* variables may be unset: they are not read again \
                     while this user exists"
                );
                Ok(true)
            }
            // Another replica created it between our read and our write.
            Err(IdentityError::EmailTaken) => Ok(false),
            Err(e) => Err(e),
        }
    }
}
