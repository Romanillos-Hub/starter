use app::query::ListNotes;
use common::paginate::PageRequest;

use crate::memory_application::{MemoryApplication, admin, member};

#[tokio::test]
async fn a_member_sees_their_own_notes_newest_first_and_an_admin_sees_all() {
    let m = MemoryApplication::new();
    let ana = member();
    m.write_note(&ana, "Primera").await;
    m.tick();
    m.write_note(&ana, "Segunda").await;
    m.write_note(&member(), "De otra").await;
    assert_eq!(titles(&m, ana).await, ["Segunda", "Primera"]);
    assert_eq!(titles(&m, admin()).await.len(), 3);
    assert_eq!(titles(&m, member()).await, [] as [String; 0]);
}

#[tokio::test]
async fn the_next_page_starts_where_the_last_one_ended() {
    let m = MemoryApplication::new();
    let ana = member();
    for title in ["Una", "Dos", "Tres"] {
        m.write_note(&ana, title).await;
        m.tick();
    }
    let mut seen = Vec::new();
    let mut after = None;
    for more in [true, false] {
        let page = PageRequest::new(Some(2), after);
        let query = ListNotes { actor: ana, page };
        let page = m.app.query.list_notes.handle(query).await.unwrap();
        seen.extend(page.items.into_iter().map(|x| x.title));
        assert_eq!(page.next.is_some(), more);
        after = page.next;
    }
    assert_eq!(seen, ["Tres", "Dos", "Una"]);
}

async fn titles(m: &MemoryApplication, actor: domain::Actor) -> Vec<String> {
    m.app
        .query
        .list_notes
        .handle(ListNotes {
            actor,
            page: PageRequest::default(),
        })
        .await
        .unwrap()
        .items
        .into_iter()
        .map(|x| x.title)
        .collect()
}
