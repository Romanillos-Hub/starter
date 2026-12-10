//! The first administrator, created at startup.
use domain::{
    UserId,
    identity::{Email, IdentityError, Locale, PlainPassword, RoleName},
};

use super::{ADMIN_ROLE, CreateUser, Identity};

/// Startup bootstrap of the first administrator (`BOOTSTRAP_ADMIN_EMAIL`,
/// `BOOTSTRAP_ADMIN_PASSWORD`; the server's config reads them).
pub struct BootstrapAdmin {
    pub email: Email,
    pub password: PlainPassword,
    /// The service's `DEFAULT_LOCALE`.
    pub locale: Locale,
}

impl Identity {
    /// Create the first administrator at startup, if no user has that email
    /// yet. Idempotent: an existing user (admin or not) is left exactly as
    /// it is, and its password is never reset. Returns whether a user was
    /// created.
    #[tracing::instrument(name = "identity.bootstrap_admin", skip_all, err)]
    pub async fn bootstrap_admin(&self, cmd: BootstrapAdmin) -> Result<bool, IdentityError> {
        if self.users.by_email(&cmd.email).await?.is_some() {
            return Ok(false);
        }
        let id = UserId::generate();
        let created = self
            .create_user(CreateUser {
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
                    user_id = %id.as_uuid(),
                    "created the bootstrap admin user from BOOTSTRAP_ADMIN_EMAIL; \
                     change its password and unset BOOTSTRAP_ADMIN_PASSWORD"
                );
                Ok(true)
            }
            // Another replica created it between our read and our write.
            Err(IdentityError::EmailTaken) => Ok(false),
            Err(e) => Err(e),
        }
    }
}
