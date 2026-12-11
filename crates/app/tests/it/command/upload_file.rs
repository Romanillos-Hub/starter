use app::{blob_key, command::UploadFile, query::GetFile, storage::FileStorage};
use bytes::Bytes;
use domain::file::{BlobId, FileError, FileEvent, FileId, FileName};

use crate::memory_application::{MemoryApplication, member};

#[tokio::test]
async fn the_bytes_are_stored_and_the_uploader_owns_the_record() {
    let m = MemoryApplication::new();
    let ana = member();
    let file_id = m.upload_file(&ana, "acta.txt", b"hola").await;
    let file = m
        .app
        .query
        .get_file
        .handle(GetFile {
            file_id,
            actor: ana,
        })
        .await
        .unwrap();
    assert_eq!(file.owner_id, ana.id.as_uuid());
    assert_eq!((file.name.as_str(), file.size), ("acta.txt", 4));
    assert!(
        file.content_type.starts_with("text/plain"),
        "decided from the bytes"
    );
    let key = blob_key(file_id, BlobId::from_uuid(file.blob_id)).unwrap();
    assert_eq!(
        m.storage.get(&key).await.unwrap(),
        Bytes::from_static(b"hola")
    );
    let names: Vec<_> = m.files.outbox().into_iter().map(|e| e.name).collect();
    assert_eq!(names, [FileEvent::UPLOADED]);
}

// scenario: files / Un archivo vacío no se sube
#[tokio::test]
async fn an_empty_file_is_refused_and_nothing_is_recorded() {
    let m = MemoryApplication::new();
    let result = m
        .app
        .command
        .upload_file
        .handle(UploadFile {
            file_id: FileId::generate(),
            actor: member(),
            name: FileName::new("vacío.txt").unwrap(),
            bytes: Bytes::new(),
        })
        .await;
    assert!(matches!(result, Err(FileError::Empty)));
    assert_eq!(m.files.outbox().len(), 0);
}
