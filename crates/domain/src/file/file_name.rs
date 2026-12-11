use super::FileError;

/// The name a file was uploaded with, as a person reads it. Only the last
/// segment of whatever path the browser sent, without control characters,
/// trimmed, 1 to 255 characters. It is data: it never becomes part of a
/// storage key or a file system path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileName(String);

impl FileName {
    pub const MAX_CHARS: usize = 255;

    pub fn new(raw: &str) -> Result<Self, FileError> {
        let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
        let clean: String = last.chars().filter(|c| !c.is_control()).collect();
        let name = clean.trim();
        if name.is_empty() || name == "." || name == ".." {
            Err(FileError::NameRequired)
        } else if name.chars().count() > Self::MAX_CHARS {
            Err(FileError::NameTooLong)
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
    use crate::DomainError;

    #[test]
    fn a_name_is_the_last_path_segment_without_control_characters() {
        assert_eq!(FileName::new("acta.pdf").unwrap().as_str(), "acta.pdf");
        assert_eq!(
            FileName::new("C:\\Users\\ana\\informe año.pdf")
                .unwrap()
                .as_str(),
            "informe año.pdf"
        );
        assert_eq!(
            FileName::new("../../etc/passwd").unwrap().as_str(),
            "passwd"
        );
        assert_eq!(
            FileName::new("  a\u{0}b\r\n.txt ").unwrap().as_str(),
            "ab.txt"
        );
        for blank in ["", "   ", "dir/", "..", "a/.", "\u{7}"] {
            assert!(
                matches!(FileName::new(blank), Err(FileError::NameRequired)),
                "{blank:?}"
            );
        }
        assert!(FileName::new(&"ñ".repeat(255)).is_ok(), "chars, not bytes");
        let too_long = FileName::new(&"a".repeat(256)).unwrap_err();
        assert!(matches!(too_long, FileError::NameTooLong));
        assert_eq!(too_long.params(), vec![("max", 255)]);
    }
}
