use app::command::{PasswordGrant, RefreshGrant};
use domain::identity::IdentityError;

use crate::memory_application::{MemoryApplication, PASSWORD};

async fn signed_in(m: &MemoryApplication) -> String {
    let (_, email) = m.create_user(&["staff"]).await;
    m.app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: email,
            password: PASSWORD.into(),
        })
        .await
        .unwrap()
        .refresh_token
}

#[tokio::test]
async fn a_refresh_token_works_once_and_is_replaced() {
    let m = MemoryApplication::new();
    let first = signed_in(&m).await;
    let refresh = |refresh_token: &str| {
        m.app.command.refresh_grant.handle(RefreshGrant {
            refresh_token: refresh_token.into(),
        })
    };
    let second = refresh(&first).await.unwrap().refresh_token;
    assert_ne!(second, first);
    assert!(refresh(&second).await.is_ok());
}

#[tokio::test]
async fn reusing_a_token_revokes_its_whole_family() {
    let m = MemoryApplication::new();
    let first = signed_in(&m).await;
    let refresh = |refresh_token: &str| {
        m.app.command.refresh_grant.handle(RefreshGrant {
            refresh_token: refresh_token.into(),
        })
    };
    let second = refresh(&first).await.unwrap().refresh_token;
    assert!(matches!(
        refresh(&first).await,
        Err(IdentityError::InvalidRefreshToken)
    ));
    assert!(matches!(
        refresh(&second).await,
        Err(IdentityError::InvalidRefreshToken)
    ));
}

#[tokio::test]
async fn an_unknown_token_is_refused() {
    let m = MemoryApplication::new();
    let result = m
        .app
        .command
        .refresh_grant
        .handle(RefreshGrant {
            refresh_token: "never issued".into(),
        })
        .await;
    assert!(matches!(result, Err(IdentityError::InvalidRefreshToken)));
}
