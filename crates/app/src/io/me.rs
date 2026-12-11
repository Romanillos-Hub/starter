use domain::{
    UserId,
    identity::{Email, RoleName},
};

/// What `GET /api/me` shows: the caller as stored now, not as the token
/// remembers them.
#[derive(Debug, Clone, PartialEq)]
pub struct Me {
    pub id: UserId,
    pub email: Email,
    pub roles: Vec<RoleName>,
}
