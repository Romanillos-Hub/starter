use super::ActivityError;

/// Trimmed, 1 to 120 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityTitle(String);

impl ActivityTitle {
    pub const MAX_CHARS: usize = 120;

    pub fn new(raw: &str) -> Result<Self, ActivityError> {
        let text = raw.trim();
        if text.is_empty() {
            Err(ActivityError::TitleRequired)
        } else if text.chars().count() > Self::MAX_CHARS {
            Err(ActivityError::TitleTooLong)
        } else {
            Ok(Self(text.to_owned()))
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
    fn a_title_is_required_and_has_a_limit() {
        assert_eq!(ActivityTitle::new(" Sí ").unwrap().as_str(), "Sí");
        assert!(ActivityTitle::new(&"ñ".repeat(120)).is_ok());
        assert!(matches!(
            ActivityTitle::new(" "),
            Err(ActivityError::TitleRequired)
        ));
        assert!(matches!(
            ActivityTitle::new(&"a".repeat(121)),
            Err(ActivityError::TitleTooLong)
        ));
    }
}
