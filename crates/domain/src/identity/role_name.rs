use super::IdentityError;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_names_are_restricted() {
        assert!(RoleName::parse("staff").is_ok());
        assert!(RoleName::parse("content-editor2").is_ok());
        for bad in ["", "Staff", "2fast", "a b", "-x", &"a".repeat(33)] {
            assert!(RoleName::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }
}
