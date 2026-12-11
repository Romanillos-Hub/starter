use app::{
    blob_key,
    command::RemoveBlob,
    query::GetFile,
    storage::{FileStorage, StorageError},
};
use domain::file::BlobId;

use crate::memory_application::{MemoryApplication, member};

#[tokio::test]
async fn the_bytes_go_and_removing_them_again_is_fine() {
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
    let blob = BlobId::from_uuid(file.blob_id);
    for _ in 0..2 {
        m.app
            .command
            .remove_blob
            .handle(RemoveBlob { file_id, blob })
            .await
            .unwrap();
    }
    let key = blob_key(file_id, blob).unwrap();
    assert!(matches!(
        m.storage.get(&key).await,
        Err(StorageError::NotFound)
    ));
}
