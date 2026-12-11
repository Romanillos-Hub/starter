use app::{command::CreateUser, query::GetMe};
use domain::{
    UserId,
    identity::{Email, IdentityError, Locale, PlainPassword, RoleName},
};

use crate::memory_application::{MemoryApplication, PASSWORD};

fn create(email: &str) -> CreateUser {
    CreateUser {
        id: UserId::generate(),
        email: Email::parse(email).unwrap(),
        locale: Locale::parse("es").unwrap(),
        password: PlainPassword::parse(PASSWORD.into()).unwrap(),
        roles: vec![RoleName::parse("staff").unwrap()],
    }
}

#[tokio::test]
async fn the_user_exists_with_their_roles() {
    let m = MemoryApplication::new();
    let cmd = create("ana@starter.test");
    let user_id = cmd.id;
    m.app.command.create_user.handle(cmd).await.unwrap();
    let me = m
        .app
        .query
        .get_me
        .handle(GetMe { user_id })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(me.email.as_str(), "ana@starter.test");
    assert_eq!(me.roles, [RoleName::parse("staff").unwrap()]);
}

#[tokio::test]
async fn an_email_in_use_is_refused() {
    let m = MemoryApplication::new();
    m.app
        .command
        .create_user
        .handle(create("ana@starter.test"))
        .await
        .unwrap();
    let again = m
        .app
        .command
        .create_user
        .handle(create("ANA@starter.test"))
        .await;
    assert!(matches!(again, Err(IdentityError::EmailTaken)));
}
