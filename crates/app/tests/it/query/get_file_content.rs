use app::query::GetFileContent;
use bytes::Bytes;
use domain::file::FileError;

use crate::memory_application::{MemoryApplication, admin, member};

#[tokio::test]
async fn the_bytes_come_with_the_file_for_whoever_may_see_it() {
    let m = MemoryApplication::new();
    let ana = member();
    let file_id = m.upload_file(&ana, "acta.txt", b"hola").await;
    let get = |actor| {
        m.app
            .query
            .get_file_content
            .handle(GetFileContent { file_id, actor })
    };
    let found = get(ana).await.unwrap();
    assert_eq!(found.bytes, Bytes::from_static(b"hola"));
    assert_eq!(found.file.name, "acta.txt");
    assert!(get(admin()).await.is_ok());
    assert!(matches!(get(member()).await, Err(FileError::NotFound)));
}
