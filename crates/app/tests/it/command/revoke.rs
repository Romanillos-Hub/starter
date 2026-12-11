use app::command::{PasswordGrant, RefreshGrant, Revoke};
use domain::identity::IdentityError;

use crate::memory_application::{MemoryApplication, PASSWORD};

#[tokio::test]
async fn signing_out_ends_that_login_only() {
    let m = MemoryApplication::new();
    let (_, email) = m.create_user(&["staff"]).await;
    let login = || {
        m.app.command.password_grant.handle(PasswordGrant {
            username: email.clone(),
            password: PASSWORD.into(),
        })
    };
    let laptop = login().await.unwrap().refresh_token;
    let phone = login().await.unwrap().refresh_token;
    m.app
        .command
        .revoke
        .handle(Revoke {
            refresh_token: laptop.clone(),
        })
        .await
        .unwrap();
    let refresh = |refresh_token: String| {
        m.app
            .command
            .refresh_grant
            .handle(RefreshGrant { refresh_token })
    };
    assert!(matches!(
        refresh(laptop).await,
        Err(IdentityError::InvalidRefreshToken)
    ));
    assert!(refresh(phone).await.is_ok());
}

#[tokio::test]
async fn an_unknown_token_is_not_an_error() {
    let m = MemoryApplication::new();
    m.app
        .command
        .revoke
        .handle(Revoke {
            refresh_token: "never issued".into(),
        })
        .await
        .unwrap();
}
