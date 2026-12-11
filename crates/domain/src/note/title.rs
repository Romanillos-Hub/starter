use super::NoteError;

/// Trimmed, 1 to 120 characters (characters, not bytes: "ñ" counts as one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title(String);

impl Title {
    pub const MAX_CHARS: usize = 120;

    pub fn new(raw: &str) -> Result<Self, NoteError> {
        let title = raw.trim();
        if title.is_empty() {
            Err(NoteError::TitleRequired)
        } else if title.chars().count() > Self::MAX_CHARS {
            Err(NoteError::TitleTooLong)
        } else {
            Ok(Self(title.to_owned()))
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

    // scenario: notes / El título es obligatorio
    #[test]
    fn title_is_required_after_trimming() {
        for blank in ["", "   ", "\t\n"] {
            assert!(matches!(Title::new(blank), Err(NoteError::TitleRequired)));
        }
        assert_eq!(Title::new("  Hola  ").unwrap().as_str(), "Hola");
    }

    // scenario: notes / El título tiene como mucho 120 caracteres
    #[test]
    fn title_has_at_most_120_characters() {
        assert!(Title::new(&"ñ".repeat(120)).is_ok(), "chars, not bytes");
        assert!(Title::new(&format!("  {}  ", "a".repeat(120))).is_ok());
        let too_long = Title::new(&"a".repeat(121)).unwrap_err();
        assert!(matches!(too_long, NoteError::TitleTooLong));
        assert_eq!(too_long.slug(), "note-title-too-long");
        assert_eq!(too_long.params(), vec![("max", 120)]);
    }
}
