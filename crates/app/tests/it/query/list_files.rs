use app::query::ListFiles;

use crate::memory_application::{MemoryApplication, admin, member};

#[tokio::test]
async fn a_member_sees_their_own_files_newest_first_and_an_admin_sees_all() {
    let m = MemoryApplication::new();
    let ana = member();
    m.upload_file(&ana, "a.txt", b"a").await;
    m.tick();
    m.upload_file(&ana, "b.txt", b"b").await;
    m.upload_file(&member(), "c.txt", b"c").await;
    assert_eq!(names(&m, ana).await, ["b.txt", "a.txt"]);
    assert_eq!(names(&m, admin()).await.len(), 3);
    assert_eq!(names(&m, member()).await, [] as [String; 0]);
}

async fn names(m: &MemoryApplication, actor: domain::Actor) -> Vec<String> {
    m.app
        .query
        .list_files
        .handle(ListFiles { actor })
        .await
        .unwrap()
        .into_iter()
        .map(|x| x.name)
        .collect()
}
