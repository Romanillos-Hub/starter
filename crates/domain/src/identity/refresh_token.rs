//! The refresh tokens of a login: what is stored about one, and what
//! using one does.
use uuid::Uuid;

use crate::UserId;

#[derive(Debug, Clone, PartialEq)]
pub struct RefreshRecord {
    pub token_hash: Vec<u8>,
    /// Shared by every token descended from the same login.
    pub family: Uuid,
    pub user_id: UserId,
    /// Unix seconds.
    pub expires_at: i64,
}

/// The token that takes the place of a used one: of the same login and the
/// same user, so the store fills those in.
#[derive(Debug, Clone, PartialEq)]
pub struct NextRefreshToken {
    pub token_hash: Vec<u8>,
    /// Unix seconds.
    pub expires_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Consumed {
    /// The token was valid. It is now marked used and the next one is stored.
    Rotated { user_id: UserId, family: Uuid },
    /// The token had ALREADY been used. Either the client retried or the
    /// token was stolen and one of the two parties is replaying it. We
    /// cannot tell which, so the whole family has been revoked and the
    /// legitimate user must log in again.
    Reused,
    /// Never issued, expired, or revoked.
    Unknown,
}
