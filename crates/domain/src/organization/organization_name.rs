use super::OrganizationError;

/// Trimmed, 1 to 100 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizationName(String);

impl OrganizationName {
    pub const MAX_CHARS: usize = 100;

    pub fn new(raw: &str) -> Result<Self, OrganizationError> {
        let name = raw.trim();
        if name.is_empty() {
            Err(OrganizationError::NameRequired)
        } else if name.chars().count() > Self::MAX_CHARS {
            Err(OrganizationError::NameTooLong)
        } else {
            Ok(Self(name.to_owned()))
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
    fn a_name_is_required_and_has_at_most_100_characters() {
        assert_eq!(OrganizationName::new(" Osa ").unwrap().as_str(), "Osa");
        assert!(OrganizationName::new(&"ñ".repeat(100)).is_ok());
        assert!(matches!(
            OrganizationName::new("  "),
            Err(OrganizationError::NameRequired)
        ));
        assert!(matches!(
            OrganizationName::new(&"a".repeat(101)),
            Err(OrganizationError::NameTooLong)
        ));
    }
}
