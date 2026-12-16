use app::query::ListFiles;
use common::paginate::PageRequest;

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

#[tokio::test]
async fn the_next_page_starts_where_the_last_one_ended() {
    let m = MemoryApplication::new();
    let ana = member();
    for name in ["1.txt", "2.txt", "3.txt"] {
        m.upload_file(&ana, name, b"x").await;
        m.tick();
    }
    let mut seen = Vec::new();
    let mut after = None;
    for more in [true, false] {
        let page = PageRequest::new(Some(2), after);
        let query = ListFiles { actor: ana, page };
        let page = m.app.query.list_files.handle(query).await.unwrap();
        seen.extend(page.items.into_iter().map(|x| x.name));
        assert_eq!(page.next.is_some(), more);
        after = page.next;
    }
    assert_eq!(seen, ["3.txt", "2.txt", "1.txt"]);
}

async fn names(m: &MemoryApplication, actor: domain::Actor) -> Vec<String> {
    m.app
        .query
        .list_files
        .handle(ListFiles {
            actor,
            page: PageRequest::default(),
        })
        .await
        .unwrap()
        .items
        .into_iter()
        .map(|x| x.name)
        .collect()
}
