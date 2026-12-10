//! How users and refresh tokens are stored (adapter crate), held to one
//! contract suite.
use super::{Consumed, Email, IdentityError, RefreshRecord, User};
use crate::UserId;

#[async_trait::async_trait]
pub trait UserStore: Send + Sync {
    /// Fails with `EmailTaken` if the email is in use.
    async fn create(&self, user: &User) -> Result<(), IdentityError>;
    async fn by_email(&self, email: &Email) -> Result<Option<User>, IdentityError>;
    async fn by_id(&self, id: UserId) -> Result<Option<User>, IdentityError>;
}

#[async_trait::async_trait]
pub trait RefreshStore: Send + Sync {
    async fn insert(&self, record: &RefreshRecord) -> Result<(), IdentityError>;
    /// Atomically check and mark a token as used (see `Consumed`). Two
    /// concurrent calls with the same token must not both get `Rotated`.
    async fn consume(&self, token_hash: &[u8], now: i64) -> Result<Consumed, IdentityError>;
    /// Log the user out everywhere.
    async fn revoke_user(&self, user_id: UserId) -> Result<(), IdentityError>;
    /// Sign-out (RFC 7009): forget the token with this hash AND every token
    /// of its family, used or not, so nothing descended from that login can
    /// be refreshed again. Other logins of the same user are untouched. An
    /// unknown hash is not an error: there is simply nothing to revoke.
    async fn revoke_family(&self, token_hash: &[u8]) -> Result<(), IdentityError>;
}
