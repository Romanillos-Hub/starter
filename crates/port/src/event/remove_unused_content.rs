//! When a file's bytes are no longer referenced, remove them from storage.
use std::sync::Arc;

use common::messaging::{Envelope, EventHandler, HandlerError};
use serde::Deserialize;
use uuid::Uuid;

use app::command::{RemoveBlob, RemoveBlobHandler};
use domain::{
    DomainError, ErrorKind,
    file::{BlobId, FileEvent, FileId},
};

/// Removes from storage the bytes a replace or a delete left unreferenced.
/// The record changed first, in its own transaction, with the event; this
/// runs afterwards, at least once, retried while storage is unreachable. A
/// redelivered event removes nothing twice: removing is idempotent.
pub struct RemoveUnusedContent {
    remove_blob: Arc<RemoveBlobHandler>,
}

impl RemoveUnusedContent {
    /// Takes only the command it runs, so the event unit needs no
    /// `Application` (and with it no token keys).
    pub fn new(remove_blob: Arc<RemoveBlobHandler>) -> Self {
        Self { remove_blob }
    }
}

/// The handler's OWN view of the two payloads, with only the fields it
/// reads: `old_blob_id` after a replace, `blob_id` after a delete.
#[derive(Deserialize)]
struct Unused {
    #[serde(rename = "file_id")]
    file: Uuid,
    #[serde(rename = "blob_id")]
    blob: Uuid,
    #[serde(rename = "old_blob_id")]
    old_blob: Option<Uuid>,
}

#[async_trait::async_trait]
impl EventHandler for RemoveUnusedContent {
    fn name(&self) -> &'static str {
        "files.remove_unused_content"
    }

    fn events(&self) -> &'static [&'static str] {
        &[FileEvent::REPLACED, FileEvent::DELETED]
    }

    async fn handle(&self, envelope: &Envelope) -> Result<(), HandlerError> {
        let unused: Unused = envelope.decode()?;
        let blob = if envelope.name == FileEvent::REPLACED {
            unused
                .old_blob
                .ok_or_else(|| HandlerError::Permanent("FileReplaced without old_blob_id".into()))?
        } else {
            unused.blob
        };
        let cmd = RemoveBlob {
            file_id: FileId::from_uuid(unused.file),
            blob: BlobId::from_uuid(blob),
        };
        self.remove_blob
            .handle(cmd)
            .await
            .map_err(|e| match e.kind() {
                ErrorKind::Internal => HandlerError::Transient(e.into()),
                _ => HandlerError::Permanent(e.into()),
            })?;
        tracing::info!(
            event = %envelope.name,
            file_id = %unused.file,
            blob_id = %blob,
            correlation_id = ?envelope.correlation_id,
            "removed unused file content"
        );
        Ok(())
    }
}
