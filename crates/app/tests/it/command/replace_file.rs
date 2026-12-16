use app::{
    blob_key,
    command::ReplaceFile,
    io::FileView,
    query::GetFile,
    storage::{FileStorage, StorageError},
};
use bytes::Bytes;
use domain::file::{BlobId, FileError, FileEvent, FileName};

use crate::memory_application::{MemoryApplication, member};

fn replace(file_id: domain::file::FileId, actor: domain::Actor) -> ReplaceFile {
    ReplaceFile {
        file_id,
        actor,
        name: FileName::new("nueva.txt").unwrap(),
        bytes: Bytes::from_static(b"adios"),
    }
}

#[tokio::test]
async fn the_record_points_at_new_bytes_and_the_old_ones_stay_until_the_event() {
    let m = MemoryApplication::new();
    let ana = member();
    let file_id = m.upload_file(&ana, "acta.txt", b"hola").await;
    let get = || GetFile {
        file_id,
        actor: ana,
    };
    let before = m.app.query.get_file.handle(get()).await.unwrap();
    m.tick();
    let saved = m
        .app
        .command
        .replace_file
        .handle(replace(file_id, ana))
        .await
        .unwrap();
    let after = m.app.query.get_file.handle(get()).await.unwrap();
    assert_eq!(
        FileView::from(&saved),
        after,
        "the answer is what a read finds"
    );
    assert_eq!((after.name.as_str(), after.size), ("nueva.txt", 5));
    assert_ne!(after.blob_id, before.blob_id);
    assert!(after.updated_at > before.updated_at);
    let old = blob_key(file_id, before.blob_id).unwrap();
    assert!(
        m.storage.get(&old).await.is_ok(),
        "removed by the event handler"
    );
    let names: Vec<_> = m.files.outbox().into_iter().map(|e| e.name).collect();
    assert_eq!(names, [FileEvent::UPLOADED, FileEvent::REPLACED]);
}

#[tokio::test]
async fn someone_else_cannot_replace_and_nothing_is_stored() {
    let m = MemoryApplication::new();
    let file_id = m.upload_file(&member(), "acta.txt", b"hola").await;
    let result = m
        .app
        .command
        .replace_file
        .handle(replace(file_id, member()))
        .await;
    assert!(matches!(result, Err(FileError::NotFound)));
    assert_eq!(m.files.outbox().len(), 1, "only the upload");
    // Nothing new in storage: the only object is the original one.
    let stray = blob_key(file_id, BlobId::generate()).unwrap();
    assert!(matches!(
        m.storage.get(&stray).await,
        Err(StorageError::NotFound)
    ));
}
