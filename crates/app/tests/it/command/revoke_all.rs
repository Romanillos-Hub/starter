use app::command::{PasswordGrant, RefreshGrant, RevokeAll};
use domain::identity::IdentityError;

use crate::memory_application::{MemoryApplication, PASSWORD};

#[tokio::test]
async fn every_login_of_the_user_ends() {
    let m = MemoryApplication::new();
    let (user_id, email) = m.create_user(&["staff"]).await;
    let mut tokens = Vec::new();
    for _ in 0..2 {
        let pair = m
            .app
            .command
            .password_grant
            .handle(PasswordGrant {
                username: email.clone(),
                password: PASSWORD.into(),
            })
            .await
            .unwrap();
        tokens.push(pair.refresh_token);
    }
    m.app
        .command
        .revoke_all
        .handle(RevokeAll { user_id })
        .await
        .unwrap();
    for refresh_token in tokens {
        let result = m
            .app
            .command
            .refresh_grant
            .handle(RefreshGrant { refresh_token })
            .await;
        assert!(matches!(result, Err(IdentityError::InvalidRefreshToken)));
    }
}
