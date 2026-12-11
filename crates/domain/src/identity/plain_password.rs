use std::fmt;

use super::IdentityError;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_need_length_and_never_print() {
        assert!(PlainPassword::parse("short".into()).is_err());
        let p = PlainPassword::parse("correct horse battery".into()).unwrap();
        assert!(!format!("{p:?}").contains("horse"));
    }
}
