//! File storage: the port the use cases keep bytes through, three
//! implementations in `adapter::storage`.
//!
//!   S3-compatible  - any provider speaking the S3 protocol (configured with
//!                    S3_* variables; AWS_* variables are never read)
//!   local folder   - the zero-setup default, like the SQLite file
//!   memory         - tests
//!
//! Storage holds BYTES ONLY. Which files exist, who owns them, their
//! original name, content type and size are facts the owning aggregate
//! records in the database. Never list a bucket to answer a business
//! question, and never let a client choose a key.
//!
//! The trait lives in the app, not in the domain (no business rule is
//! about where bytes are kept) and not in the adapter crate (Cargo forbids
//! app -> adapter); the service picks the implementation.
use std::time::Duration;

use bytes::Bytes;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("object key is not valid")]
    InvalidKey,
    #[error("object not found")]
    NotFound,
    #[error("storage failure")]
    Backend(#[source] BoxError),
}

/// Where an object lives. Keys are built by our code from ids we generated
/// (`ObjectKey::new(["bookings", &id.to_string(), "ticket.pdf"])`), never
/// taken from user input: a user-supplied file name belongs in the database.
/// Segments are restricted to `[A-Za-z0-9._-]`, which rules out traversal
/// (`..`), absolute paths and anything a backend might interpret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectKey(String);

impl ObjectKey {
    pub fn new<S: AsRef<str>>(segments: impl IntoIterator<Item = S>) -> Result<Self, StorageError> {
        let mut key = String::new();
        for segment in segments {
            let segment = segment.as_ref();
            let valid = !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
            if !valid {
                return Err(StorageError::InvalidKey);
            }
            if !key.is_empty() {
                key.push('/');
            }
            key.push_str(segment);
        }
        if key.is_empty() || key.len() > 512 {
            Err(StorageError::InvalidKey)
        } else {
            Ok(Self(key))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[async_trait::async_trait]
pub trait FileStorage: Send + Sync {
    /// Store (or overwrite) an object. `content_type` is what a browser will
    /// be told when it downloads through a signed URL.
    async fn put(
        &self,
        key: &ObjectKey,
        bytes: Bytes,
        content_type: &str,
    ) -> Result<(), StorageError>;

    async fn get(&self, key: &ObjectKey) -> Result<Bytes, StorageError>;

    /// Deleting something that is not there is not an error, so a retried
    /// delete (event handlers are at-least-once) is harmless.
    async fn delete(&self, key: &ObjectKey) -> Result<(), StorageError>;

    /// A time-limited link the client can download from directly, or `None`
    /// when the backend cannot make one (local folder, memory). On `None`
    /// the HTTP port streams the bytes itself with `get`.
    async fn download_url(
        &self,
        key: &ObjectKey,
        expires_in: Duration,
    ) -> Result<Option<String>, StorageError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_reject_anything_that_could_escape_or_confuse() {
        assert_eq!(
            ObjectKey::new(["bookings", "0193-abc", "ticket.pdf"])
                .unwrap()
                .as_str(),
            "bookings/0193-abc/ticket.pdf"
        );
        for bad in [
            vec![],
            vec![""],
            vec![".."],
            vec!["a", "..", "b"],
            vec!["."],
            vec!["a/b"],
            vec!["/etc"],
            vec!["a b"],
            vec!["ñ"],
            vec!["a\\b"],
        ] {
            assert!(ObjectKey::new(&bad).is_err(), "{bad:?} should be rejected");
        }
    }
}
