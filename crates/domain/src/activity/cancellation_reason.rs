use super::ActivityError;

/// Trimmed, 1 to 500 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancellationReason(String);

impl CancellationReason {
    pub const MAX_CHARS: usize = 500;

    pub fn new(raw: &str) -> Result<Self, ActivityError> {
        let text = raw.trim();
        if text.is_empty() {
            Err(ActivityError::ReasonRequired)
        } else if text.chars().count() > Self::MAX_CHARS {
            Err(ActivityError::ReasonTooLong)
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
    fn a_reason_is_required_and_has_a_limit() {
        assert_eq!(CancellationReason::new(" Sí ").unwrap().as_str(), "Sí");
        assert!(CancellationReason::new(&"ñ".repeat(500)).is_ok());
        assert!(matches!(
            CancellationReason::new(" "),
            Err(ActivityError::ReasonRequired)
        ));
        assert!(matches!(
            CancellationReason::new(&"a".repeat(501)),
            Err(ActivityError::ReasonTooLong)
        ));
    }
}
