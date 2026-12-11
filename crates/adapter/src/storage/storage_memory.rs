//! Files in memory: the fake of component tests.
use std::time::Duration;

use bytes::Bytes;
use object_store::{PutOptions, memory::InMemory};

use app::storage::{FileStorage, ObjectKey, StorageError};

#[derive(Default)]
pub struct StorageMemory {
    store: InMemory,
}

impl StorageMemory {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait::async_trait]
impl FileStorage for StorageMemory {
    async fn put(&self, key: &ObjectKey, bytes: Bytes, _: &str) -> Result<(), StorageError> {
        super::put(&self.store, key, bytes, PutOptions::default()).await
    }

    async fn get(&self, key: &ObjectKey) -> Result<Bytes, StorageError> {
        super::get(&self.store, key).await
    }

    async fn delete(&self, key: &ObjectKey) -> Result<(), StorageError> {
        super::delete(&self.store, key).await
    }

    /// Never: the HTTP port streams the bytes itself.
    async fn download_url(
        &self,
        _: &ObjectKey,
        _: Duration,
    ) -> Result<Option<String>, StorageError> {
        Ok(None)
    }
}
