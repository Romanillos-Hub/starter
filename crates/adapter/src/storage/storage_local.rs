//! Files in a local folder: the zero-setup default (`./data/files`), like
//! the SQLite file.
use std::{path::Path, time::Duration};

use bytes::Bytes;
use object_store::{PutOptions, local::LocalFileSystem};

use app::storage::{FileStorage, ObjectKey, StorageError};

pub struct StorageLocal {
    store: LocalFileSystem,
}

impl StorageLocal {
    /// Creates the folder if it does not exist.
    pub fn new(dir: &Path) -> Result<Self, StorageError> {
        std::fs::create_dir_all(dir).map_err(super::backend)?;
        let store = LocalFileSystem::new_with_prefix(dir).map_err(super::backend)?;
        Ok(Self { store })
    }
}

#[async_trait::async_trait]
impl FileStorage for StorageLocal {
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
