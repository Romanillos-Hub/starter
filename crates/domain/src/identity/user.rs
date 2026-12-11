//! A user: who someone is to every hub API, and which roles they hold.
use std::fmt;

use super::{Email, Locale, RoleName};
use crate::UserId;

mod factory;

#[derive(Clone, PartialEq)]
pub struct User {
    id: UserId,
    email: Email,
    locale: Locale,
    password_hash: String,
    roles: Vec<RoleName>,
    disabled: bool,
}

impl User {
    pub fn id(&self) -> UserId {
        self.id
    }
    pub fn email(&self) -> &Email {
        &self.email
    }
    pub fn locale(&self) -> &Locale {
        &self.locale
    }
    pub fn password_hash(&self) -> &str {
        &self.password_hash
    }
    pub fn roles(&self) -> &[RoleName] {
        &self.roles
    }
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }
}

impl fmt::Debug for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("User")
            .field("id", &self.id)
            .field("email", &self.email)
            .field("roles", &self.roles)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive() // never the hash
    }
}
