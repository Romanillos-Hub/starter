use app::command::PasswordGrant;
use domain::identity::IdentityError;

use crate::memory_application::{MemoryApplication, PASSWORD};

#[tokio::test]
async fn the_right_password_gets_a_token_pair() {
    let m = MemoryApplication::new();
    let (_, email) = m.create_user(&["staff"]).await;
    let pair = m
        .app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: email.to_uppercase(),
            password: PASSWORD.into(),
        })
        .await
        .unwrap();
    assert_ne!(pair.access_token, "");
    assert_ne!(pair.refresh_token, "");
    assert_eq!(pair.expires_in, 600);
}

#[tokio::test]
async fn a_wrong_password_and_an_unknown_user_get_the_same_answer() {
    let m = MemoryApplication::new();
    let (_, email) = m.create_user(&["staff"]).await;
    for (username, password) in [
        (email.as_str(), "wrong password here"),
        ("nobody@starter.test", PASSWORD),
        ("not an email", PASSWORD),
    ] {
        let result = m
            .app
            .command
            .password_grant
            .handle(PasswordGrant {
                username: username.into(),
                password: password.into(),
            })
            .await;
        assert!(
            matches!(result, Err(IdentityError::InvalidCredentials)),
            "{username}"
        );
    }
}
