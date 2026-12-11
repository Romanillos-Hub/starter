use super::NoteError;

/// Up to 10 000 characters; may be empty. Kept exactly as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body(String);

impl Body {
    pub const MAX_CHARS: usize = 10_000;

    pub fn new(raw: &str) -> Result<Self, NoteError> {
        if raw.chars().count() > Self::MAX_CHARS {
            Err(NoteError::BodyTooLong)
        } else {
            Ok(Self(raw.to_owned()))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DomainError;

    // scenario: notes / El texto tiene como mucho 10.000 caracteres
    #[test]
    fn body_has_at_most_10000_characters() {
        assert!(Body::new("").is_ok());
        assert!(Body::new(&"é".repeat(10_000)).is_ok());
        let too_long = Body::new(&"a".repeat(10_001)).unwrap_err();
        assert!(matches!(too_long, NoteError::BodyTooLong));
        assert_eq!(too_long.params(), vec![("max", 10_000)]);
    }
}
