use super::FileError;

/// Bytes, never zero: an empty upload is a mistake worth telling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteSize(u64);

impl ByteSize {
    pub fn new(bytes: u64) -> Result<Self, FileError> {
        if bytes == 0 {
            Err(FileError::Empty)
        } else {
            Ok(Self(bytes))
        }
    }
    pub fn get(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DomainError;

    // scenario: files / Un archivo vacío no se sube
    #[test]
    fn an_empty_file_is_refused() {
        let err = ByteSize::new(0).unwrap_err();
        assert!(matches!(err, FileError::Empty));
        assert_eq!(err.slug(), "file-empty");
        assert_eq!(ByteSize::new(1).unwrap().get(), 1);
    }
}
