//! Files in any S3-compatible bucket: the only backend that signs download
//! URLs and keeps a content type next to the object.
use std::{sync::Arc, time::Duration};

use bytes::Bytes;
use object_store::{
    Attribute, Attributes, PutOptions,
    aws::{AmazonS3, AmazonS3Builder},
    signer::Signer,
};

use app::storage::{FileStorage, ObjectKey, StorageError};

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

pub struct StorageS3 {
    store: Arc<AmazonS3>,
}

impl StorageS3 {
    pub fn new(config: &S3Config) -> Result<Self, StorageError> {
        // `new()`, not `from_env()`: nothing is read from AWS_* variables.
        let store = AmazonS3Builder::new()
            .with_endpoint(&config.endpoint)
            .with_region(&config.region)
            .with_bucket_name(&config.bucket)
            .with_access_key_id(&config.access_key_id)
            .with_secret_access_key(&config.secret_access_key)
            .with_virtual_hosted_style_request(!config.path_style)
            // Plain http is only for a local test server.
            .with_allow_http(config.endpoint.starts_with("http://"))
            .build()
            .map_err(super::backend)?;
        Ok(Self {
            store: Arc::new(store),
        })
    }
}

#[async_trait::async_trait]
impl FileStorage for StorageS3 {
    async fn put(
        &self,
        key: &ObjectKey,
        bytes: Bytes,
        content_type: &str,
    ) -> Result<(), StorageError> {
        let mut attributes = Attributes::new();
        attributes.insert(Attribute::ContentType, content_type.to_owned().into());
        let options = PutOptions {
            attributes,
            ..PutOptions::default()
        };
        super::put(self.store.as_ref(), key, bytes, options).await
    }

    async fn get(&self, key: &ObjectKey) -> Result<Bytes, StorageError> {
        super::get(self.store.as_ref(), key).await
    }

    async fn delete(&self, key: &ObjectKey) -> Result<(), StorageError> {
        super::delete(self.store.as_ref(), key).await
    }

    async fn download_url(
        &self,
        key: &ObjectKey,
        expires_in: Duration,
    ) -> Result<Option<String>, StorageError> {
        let url = self
            .store
            .signed_url(http::Method::GET, &super::path(key), expires_in)
            .await
            .map_err(super::map)?;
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
