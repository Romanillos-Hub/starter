//! What can go wrong in identity.
use super::PlainPassword;
use crate::BoxError;

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("email address is not valid")]
    InvalidEmail,
    #[error("locale must look like `es` or `es-ES`")]
    InvalidLocale,
    #[error("role names are 1-32 chars: lowercase letters, digits and '-', starting with a letter")]
    InvalidRole,
    #[error("password must be at least {min} characters", min = PlainPassword::MIN_LEN)]
    WeakPassword,
    #[error("a user with this email already exists")]
    EmailTaken,
    /// Wrong email, wrong password and disabled account are ONE error on
    /// purpose: telling them apart tells an attacker which emails exist.
    #[error("invalid credentials")]
    InvalidCredentials,
    /// Refresh token unknown, expired, already used, or revoked.
    #[error("refresh token is not valid")]
    InvalidRefreshToken,
    #[error("infrastructure failure")]
    Infra(#[source] BoxError),
}

impl IdentityError {
    pub fn infra(e: impl Into<BoxError>) -> Self {
        Self::Infra(e.into())
    }

    pub fn slug(&self) -> &'static str {
        match self {
            Self::InvalidEmail => "identity-invalid-email",
            Self::InvalidLocale => "identity-invalid-locale",
            Self::InvalidRole => "identity-invalid-role",
            Self::WeakPassword => "identity-weak-password",
            Self::EmailTaken => "identity-email-taken",
            Self::InvalidCredentials => "identity-invalid-credentials",
            Self::InvalidRefreshToken => "identity-invalid-refresh-token",
            Self::Infra(_) => "internal-error",
        }
    }
}
