use super::IdentityError;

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
}
