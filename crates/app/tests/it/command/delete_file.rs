use app::{blob_key, command::DeleteFile, query::GetFile, storage::FileStorage};
use domain::file::{BlobId, FileError, FileEvent};

use crate::memory_application::{MemoryApplication, admin, member};

#[tokio::test]
async fn the_record_goes_now_and_the_bytes_when_the_event_is_handled() {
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
    m.app
        .command
        .delete_file
        .handle(DeleteFile {
            file_id,
            actor: admin(),
        })
        .await
        .unwrap();
    let gone = m
        .app
        .query
        .get_file
        .handle(GetFile {
            file_id,
            actor: ana,
        })
        .await;
    assert!(matches!(gone, Err(FileError::NotFound)));
    let key = blob_key(file_id, BlobId::from_uuid(file.blob_id)).unwrap();
    assert!(m.storage.get(&key).await.is_ok());
    let names: Vec<_> = m.files.outbox().into_iter().map(|e| e.name).collect();
    assert_eq!(names, [FileEvent::UPLOADED, FileEvent::DELETED]);
}

#[tokio::test]
async fn someone_else_cannot_delete() {
    let m = MemoryApplication::new();
    let file_id = m.upload_file(&member(), "acta.txt", b"hola").await;
    let result = m
        .app
        .command
        .delete_file
        .handle(DeleteFile {
            file_id,
            actor: member(),
        })
        .await;
    assert!(matches!(result, Err(FileError::NotFound)));
}
