//! The two ways a `User` comes into existence: created by an admin (or
//! the startup bootstrap), or rehydrated from storage.
use super::User;
use crate::UserId;
use crate::identity::{Email, Locale, RoleName};

impl User {
    pub fn new(
        id: UserId,
        email: Email,
        locale: Locale,
        password_hash: String,
        roles: Vec<RoleName>,
    ) -> Self {
        Self::rehydrate(id, email, locale, password_hash, roles, false)
    }

    pub fn rehydrate(
        id: UserId,
        email: Email,
        locale: Locale,
        password_hash: String,
        mut roles: Vec<RoleName>,
        disabled: bool,
    ) -> Self {
        roles.sort();
        roles.dedup();
        Self {
            id,
            email,
            locale,
            password_hash,
            roles,
            disabled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_debug_omits_the_hash() {
        let u = User::new(
            UserId::generate(),
            Email::parse("ana@example.es").unwrap(),
            Locale::parse("es").unwrap(),
            "$argon2id$secret".into(),
            vec![
                RoleName::parse("staff").unwrap(),
                RoleName::parse("staff").unwrap(),
            ],
        );
        assert!(!format!("{u:?}").contains("argon2"));
        assert_eq!(u.roles().len(), 1, "duplicate roles collapse");
    }
}
