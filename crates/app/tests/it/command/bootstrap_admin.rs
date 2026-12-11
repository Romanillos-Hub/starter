use app::command::{ADMIN_ROLE, BootstrapAdmin, PasswordGrant};
use domain::identity::{Email, IdentityError, Locale, PlainPassword};

use crate::memory_application::{MemoryApplication, PASSWORD};

fn bootstrap(password: &str) -> BootstrapAdmin {
    BootstrapAdmin {
        email: Email::parse("admin@starter.test").unwrap(),
        password: PlainPassword::parse(password.into()).unwrap(),
        locale: Locale::parse("es").unwrap(),
    }
}

#[tokio::test]
async fn the_first_admin_is_created_once_and_its_password_never_reset() {
    let m = MemoryApplication::new();
    let bootstrap_admin = &m.app.command.bootstrap_admin;
    assert!(bootstrap_admin.handle(bootstrap(PASSWORD)).await.unwrap());
    assert!(
        !bootstrap_admin
            .handle(bootstrap("another long password"))
            .await
            .unwrap()
    );
    let grant = |password: &str| PasswordGrant {
        username: "admin@starter.test".into(),
        password: password.into(),
    };
    assert!(
        m.app
            .command
            .password_grant
            .handle(grant(PASSWORD))
            .await
            .is_ok()
    );
    assert!(matches!(
        m.app
            .command
            .password_grant
            .handle(grant("another long password"))
            .await,
        Err(IdentityError::InvalidCredentials)
    ));
    assert_eq!(ADMIN_ROLE, "admin");
}
