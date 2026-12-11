use app::query::ListNotes;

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

async fn titles(m: &MemoryApplication, actor: domain::Actor) -> Vec<String> {
    m.app
        .query
        .list_notes
        .handle(ListNotes { actor })
        .await
        .unwrap()
        .into_iter()
        .map(|x| x.title)
        .collect()
}
