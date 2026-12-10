//! The backends, on `object_store`: S3-compatible, a local folder, memory.
use std::{path::Path as FsPath, sync::Arc, time::Duration};

use bytes::Bytes;
use object_store::{
    Attribute, Attributes, ObjectStore, ObjectStoreExt, PutOptions, PutPayload,
    aws::{AmazonS3, AmazonS3Builder},
    local::LocalFileSystem,
    memory::InMemory,
    path::Path,
    signer::Signer,
};

use super::{BoxError, FileStorage, ObjectKey, StorageError};

/// Settings for any S3-compatible provider.
#[derive(Clone)]
pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    /// `true`: `https://endpoint/bucket/key` (works everywhere, the default).
    /// `false`: `https://bucket.endpoint/key` (some providers require it).
    pub path_style: bool,
}

impl S3Config {
    /// Read the `S3_*` variables through `lookup` (pass
    /// `|name| std::env::var(name).ok()` in `main`).
    ///
    /// `S3_BUCKET` unset means "no S3": `Ok(None)`. If it is set, the other
    /// required variables must be too; a half-configured S3 is a startup
    /// error, not a silent fallback to the local folder.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let get = |name: &str| {
            lookup(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let Some(bucket) = get("S3_BUCKET") else {
            return Ok(None);
        };
        let required =
            |name: &str| get(name).ok_or(format!("S3_BUCKET is set, so {name} is required"));
        let path_style = match get("S3_FORCE_PATH_STYLE").as_deref() {
            None | Some("true" | "1") => true,
            Some("false" | "0") => false,
            Some(other) => {
                return Err(format!(
                    "S3_FORCE_PATH_STYLE must be true or false, got {other:?}"
                ));
            }
        };
        Ok(Some(Self {
            endpoint: required("S3_ENDPOINT")?,
            region: get("S3_REGION").unwrap_or_else(|| "us-east-1".to_owned()),
            bucket,
            access_key_id: required("S3_ACCESS_KEY_ID")?,
            secret_access_key: required("S3_SECRET_ACCESS_KEY")?,
            path_style,
        }))
    }
}

/// The hub rule for choosing a backend, mirroring `DATABASE_URL`:
/// S3 when configured, otherwise a local folder whose path is logged.
pub fn connect(
    s3: Option<S3Config>,
    default_dir: &FsPath,
) -> Result<Arc<dyn FileStorage>, StorageError> {
    if let Some(config) = s3 {
        tracing::info!(backend = "s3", endpoint = %config.endpoint, bucket = %config.bucket, "file storage ready");
        Ok(Arc::new(Storage::s3(&config)?))
    } else {
        tracing::warn!(
            backend = "local", dir = %default_dir.display(),
            "S3_BUCKET is not set; storing files in a local folder"
        );
        Ok(Arc::new(Storage::local(default_dir)?))
    }
}

/// All three backends are the same code over `object_store`; they differ
/// only in how they are built.
pub struct Storage {
    store: Arc<dyn ObjectStore>,
    /// Present only for S3: the only backend that can sign URLs and that
    /// keeps a content type next to the object.
    s3: Option<Arc<AmazonS3>>,
}

impl Storage {
    pub fn s3(config: &S3Config) -> Result<Self, StorageError> {
        // `new()`, not `from_env()`: nothing is read from AWS_* variables.
        let s3 = AmazonS3Builder::new()
            .with_endpoint(&config.endpoint)
            .with_region(&config.region)
            .with_bucket_name(&config.bucket)
            .with_access_key_id(&config.access_key_id)
            .with_secret_access_key(&config.secret_access_key)
            .with_virtual_hosted_style_request(!config.path_style)
            // Plain http is only for a local test server.
            .with_allow_http(config.endpoint.starts_with("http://"))
            .build()
            .map_err(backend)?;
        let s3 = Arc::new(s3);
        Ok(Self {
            store: s3.clone(),
            s3: Some(s3),
        })
    }

    pub fn local(dir: &FsPath) -> Result<Self, StorageError> {
        std::fs::create_dir_all(dir).map_err(backend)?;
        let store = LocalFileSystem::new_with_prefix(dir).map_err(backend)?;
        Ok(Self {
            store: Arc::new(store),
            s3: None,
        })
    }

    pub fn memory() -> Self {
        Self {
            store: Arc::new(InMemory::new()),
            s3: None,
        }
    }
}

fn backend(e: impl Into<BoxError>) -> StorageError {
    StorageError::Backend(e.into())
}

fn map(e: object_store::Error) -> StorageError {
    match e {
        object_store::Error::NotFound { .. } => StorageError::NotFound,
        other => backend(other),
    }
}

#[async_trait::async_trait]
impl FileStorage for Storage {
    async fn put(
        &self,
        key: &ObjectKey,
        bytes: Bytes,
        content_type: &str,
    ) -> Result<(), StorageError> {
        let mut options = PutOptions::default();
        if self.s3.is_some() {
            let mut attributes = Attributes::new();
            attributes.insert(Attribute::ContentType, content_type.to_owned().into());
            options.attributes = attributes;
        }
        self.store
            .put_opts(&Path::from(key.as_str()), PutPayload::from(bytes), options)
            .await
            .map_err(map)?;
        Ok(())
    }

    async fn get(&self, key: &ObjectKey) -> Result<Bytes, StorageError> {
        let found = self
            .store
            .get(&Path::from(key.as_str()))
            .await
            .map_err(map)?;
        found.bytes().await.map_err(map)
    }

    async fn delete(&self, key: &ObjectKey) -> Result<(), StorageError> {
        match self
            .store
            .delete(&Path::from(key.as_str()))
            .await
            .map_err(map)
        {
            Ok(()) | Err(StorageError::NotFound) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn download_url(
        &self,
        key: &ObjectKey,
        expires_in: Duration,
    ) -> Result<Option<String>, StorageError> {
        let Some(s3) = &self.s3 else { return Ok(None) };
        let url = s3
            .signed_url(
                axum::http::Method::GET,
                &Path::from(key.as_str()),
                expires_in,
            )
            .await
            .map_err(map)?;
        Ok(Some(url.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        |name| {
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn s3_config_is_all_or_nothing() {
        assert!(S3Config::from_lookup(lookup(&[])).unwrap().is_none());
        // AWS_* variables are not a way to configure it.
        assert!(
            S3Config::from_lookup(lookup(&[("AWS_ACCESS_KEY_ID", "x")]))
                .unwrap()
                .is_none()
        );

        let err = S3Config::from_lookup(lookup(&[("S3_BUCKET", "files")]))
            .err()
            .unwrap();
        assert!(err.contains("S3_ENDPOINT"), "{err}");

        let full = [
            ("S3_BUCKET", "files"),
            ("S3_ENDPOINT", "https://s3.example.net"),
            ("S3_ACCESS_KEY_ID", "id"),
            ("S3_SECRET_ACCESS_KEY", "secret"),
        ];
        let config = S3Config::from_lookup(lookup(&full)).unwrap().unwrap();
        assert_eq!(
            (config.region.as_str(), config.path_style),
            ("us-east-1", true)
        );
    }
}
