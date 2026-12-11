use app::query::GetFile;
use domain::file::FileError;

use crate::memory_application::{MemoryApplication, admin, member};

#[tokio::test]
async fn the_owner_and_admins_see_it_and_nobody_else() {
    let m = MemoryApplication::new();
    let ana = member();
    let file_id = m.upload_file(&ana, "acta.txt", b"hola").await;
    let get = |actor| m.app.query.get_file.handle(GetFile { file_id, actor });
    let file = get(ana).await.unwrap();
    assert_eq!((file.name.as_str(), file.size), ("acta.txt", 4));
    assert!(get(admin()).await.is_ok());
    assert!(matches!(get(member()).await, Err(FileError::NotFound)));
}
