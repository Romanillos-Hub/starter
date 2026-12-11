use super::{BlobId, ByteSize, ContentType, FileName};

/// What was uploaded, already checked: the parts `upload` and `replace` need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub name: FileName,
    pub content_type: ContentType,
    pub size: ByteSize,
    pub blob: BlobId,
}

#[cfg(test)]
impl Content {
    /// A valid content for tests of this module's other files.
    pub(super) fn example(name: &str, size: u64) -> Self {
        Self {
            name: FileName::new(name).unwrap(),
            content_type: ContentType::new("text/plain; charset=utf-8").unwrap(),
            size: ByteSize::new(size).unwrap(),
            blob: BlobId::generate(),
        }
    }
}
