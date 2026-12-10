//! File storage (hub common): one port, three backends.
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
//! The port (`FileStorage`, `ObjectKey`) is pure, so the app layer can use
//! it; the backends (`object.rs`) need the `storage` feature.
use std::{sync::Arc, time::Duration};

use bytes::Bytes;

#[cfg(feature = "storage")]
mod object;
#[cfg(feature = "storage")]
pub use object::{S3Config, Storage, connect};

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

/// `/health` check: can we reach the storage backend with our credentials?
/// It asks for an object that does not exist; "not found" is the healthy
/// answer. Not critical by default: most of a service works without files.
pub struct StorageHealth(pub Arc<dyn FileStorage>);

#[async_trait::async_trait]
impl crate::health::HealthCheck for StorageHealth {
    fn name(&self) -> &'static str {
        "storage"
    }
    fn critical(&self) -> bool {
        false
    }
    async fn check(&self) -> Result<(), BoxError> {
        let probe = ObjectKey::new(["health", "probe"]).map_err(Box::new)?;
        match self.0.get(&probe).await {
            Ok(_) | Err(StorageError::NotFound) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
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
