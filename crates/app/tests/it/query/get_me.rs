use app::query::GetMe;
use domain::UserId;

use crate::memory_application::MemoryApplication;

#[tokio::test]
async fn the_caller_as_stored_now() {
    let m = MemoryApplication::new();
    let (user_id, email) = m.create_user(&["staff", "editor"]).await;
    let me = m
        .app
        .query
        .get_me
        .handle(GetMe { user_id })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(me.id, user_id);
    assert_eq!(me.email.as_str(), email);
    let roles: Vec<_> = me
        .roles
        .iter()
        .map(domain::identity::RoleName::as_str)
        .collect();
    assert_eq!(roles, ["editor", "staff"]);
}

#[tokio::test]
async fn a_user_who_is_gone_is_nobody() {
    let m = MemoryApplication::new();
    let me = m
        .app
        .query
        .get_me
        .handle(GetMe {
            user_id: UserId::generate(),
        })
        .await
        .unwrap();
    assert!(me.is_none());
}
