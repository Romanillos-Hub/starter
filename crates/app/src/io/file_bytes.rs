use bytes::Bytes;

use super::FileView;

/// A file and its bytes, as `GetFileContent` returns them.
pub struct FileBytes {
    pub file: FileView,
    pub bytes: Bytes,
}
