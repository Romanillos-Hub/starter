use super::FileError;

/// A media type the server decided from the bytes. Never what the client
/// said: building one is the job of the code that inspected the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentType(String);

impl ContentType {
    pub fn new(raw: &str) -> Result<Self, FileError> {
        let valid = !raw.is_empty()
            && raw.len() <= 100
            && raw.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
        if valid {
            Ok(Self(raw.to_owned()))
        } else {
            Err(FileError::infra(format!("not a content type: {raw:?}")))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
