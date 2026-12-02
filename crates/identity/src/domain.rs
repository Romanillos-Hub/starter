use std::fmt;

use uuid::Uuid;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UserId(Uuid);

impl UserId {
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

/// Normalised (trimmed, lowercase) so `Ana@x.es` and `ana@x.es` are one user.
/// Validation is intentionally loose: the only real proof an address works
/// is sending mail to it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Email(String);

impl Email {
    pub fn parse(raw: &str) -> Result<Self, IdentityError> {
        let email = raw.trim().to_lowercase();
        let valid = email.len() <= 254
            && !email.chars().any(char::is_whitespace)
            && matches!(email.split_once('@'), Some((local, domain))
                if !local.is_empty() && domain.contains('.') && !domain.contains('@')
                    && !domain.starts_with('.') && !domain.ends_with('.'));
        if valid {
            Ok(Self(email))
        } else {
            Err(IdentityError::InvalidEmail)
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The language the user reads: `es`, or `es-ES` when the region matters
/// (a BCP 47 language tag, limited to language + optional region).
///
/// The API itself is never translated (the frontend translates error slugs).
/// This exists for text the BACKEND writes with no frontend involved: emails,
/// generated documents, push notifications. Those are produced in event
/// handlers, long after the request and its `Accept-Language` are gone, so
/// the stored locale is the only reliable source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Locale(String);

impl Locale {
    /// Accepts what browsers and people actually send (`ES`, `es_es`) and
    /// stores the canonical form (`es`, `es-ES`).
    pub fn parse(raw: &str) -> Result<Self, IdentityError> {
        let raw = raw.trim().replace('_', "-");
        let (language, region) = match raw.split_once('-') {
            Some((language, region)) => (language, Some(region)),
            None => (raw.as_str(), None),
        };
        let letters = |s: &str, range: std::ops::RangeInclusive<usize>| {
            range.contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphabetic())
        };
        if !letters(language, 2..=3) || region.is_some_and(|r| !letters(r, 2..=2)) {
            return Err(IdentityError::InvalidLocale);
        }
        let language = language.to_ascii_lowercase();
        Ok(Self(match region {
            Some(region) => format!("{language}-{}", region.to_ascii_uppercase()),
            None => language,
        }))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// `es` for both `es` and `es-ES`: what a template function matches on
    /// first, falling back to the service's default language.
    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }
}

/// A role is just a name here. What it permits is decided by each context's
/// own domain policy, never by this one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoleName(String);

impl RoleName {
    pub fn parse(raw: &str) -> Result<Self, IdentityError> {
        let mut chars = raw.chars();
        let valid = raw.len() <= 32
            && chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if valid {
            Ok(Self(raw.to_owned()))
        } else {
            Err(IdentityError::InvalidRole)
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A password as typed. It has no `Display`, and `Debug` is redacted, so it
/// cannot end up in a log line by accident.
pub struct PlainPassword(String);

impl PlainPassword {
    pub const MIN_LEN: usize = 12;

    /// Length is the only rule: it is what actually makes a password strong,
    /// and composition rules mostly push people towards `Password1!`.
    pub fn parse(raw: String) -> Result<Self, IdentityError> {
        if raw.chars().count() >= Self::MIN_LEN && raw.len() <= 1024 {
            Ok(Self(raw))
        } else {
            Err(IdentityError::WeakPassword)
        }
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PlainPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PlainPassword(<redacted>)")
    }
}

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

#[derive(Debug, Clone, PartialEq)]
pub struct RefreshRecord {
    pub token_hash: Vec<u8>,
    /// Shared by every token descended from the same login.
    pub family: Uuid,
    pub user_id: UserId,
    /// Unix seconds.
    pub expires_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Consumed {
    /// The token was valid and is now marked used.
    Rotated { user_id: UserId, family: Uuid },
    /// The token had ALREADY been used. Either the client retried or the
    /// token was stolen and one of the two parties is replaying it. We
    /// cannot tell which, so the whole family has been revoked and the
    /// legitimate user must log in again.
    Reused,
    /// Never issued, expired, or revoked.
    Unknown,
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_is_normalised_and_validated() {
        assert_eq!(
            Email::parse("  Ana@Example.ES ").unwrap().as_str(),
            "ana@example.es"
        );
        for bad in [
            "", "ana", "@x.es", "ana@", "ana@x", "a b@x.es", "a@b@c.es", "a@.es", "a@x.",
        ] {
            assert!(Email::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn role_names_are_restricted() {
        assert!(RoleName::parse("staff").is_ok());
        assert!(RoleName::parse("content-editor2").is_ok());
        for bad in ["", "Staff", "2fast", "a b", "-x", &"a".repeat(33)] {
            assert!(RoleName::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn passwords_need_length_and_never_print() {
        assert!(PlainPassword::parse("short".into()).is_err());
        let p = PlainPassword::parse("correct horse battery".into()).unwrap();
        assert!(!format!("{p:?}").contains("horse"));
    }

    #[test]
    fn locale_is_normalised_and_validated() {
        for (raw, canonical) in [
            ("es", "es"),
            (" ES ", "es"),
            ("es_es", "es-ES"),
            ("pt-br", "pt-BR"),
        ] {
            assert_eq!(Locale::parse(raw).unwrap().as_str(), canonical);
        }
        assert_eq!(Locale::parse("es-ES").unwrap().language(), "es");
        for bad in [
            "", "e", "spanish", "es-", "es-ESP", "es-E1", "es-ES-x", "../x",
        ] {
            assert!(Locale::parse(bad).is_err(), "{bad:?}");
        }
    }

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
