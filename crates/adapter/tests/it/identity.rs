//! One contract suite for every store implementation (memory, SQLite,
//! Postgres, libSQL). Postgres cases run only when `TEST_POSTGRES_URL` is
//! set, libSQL cases only when `LIBSQL_TEST_URL` is (plus
//! `LIBSQL_TEST_AUTH_TOKEN` for a server that wants one). Both databases are
//! shared by every test: each test uses its own ids and emails.
use std::{any::Any, sync::Arc};

use adapter::{activity::ActivityMemoryRepository, organization::OrganizationMemoryRepository};
use adapter::{
    file::FileMemoryRepository, identity::IdentityMemoryStore, note::NoteMemoryRepository,
    password_hasher_argon2::PasswordHasherArgon2, random_bytes_os::RandomBytesOs,
    storage::StorageMemory, token_signer_ed25519::TokenSignerEd25519,
};
use app::{
    Application, IdentityOutputs, Outputs,
    command::{BootstrapAdmin, CreateUser, PasswordGrant, RefreshGrant, Revoke},
    query::GetMe,
    token_issuer::TokenConfig,
};
use common::clock::SystemClock;
use domain::{UserId, identity::*};
use uuid::Uuid;

trait Store: UserStore + RefreshStore {}
impl<T: UserStore + RefreshStore> Store for T {}

type Fixture = Option<(Arc<dyn Store>, Box<dyn Any + Send>)>;

async fn memory() -> Fixture {
    Some((Arc::new(IdentityMemoryStore::default()), Box::new(())))
}

// Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
// one backend: the template's `script/prune.sh` deletes the backends a
// project does not keep.

// db:sqlite:begin
async fn sqlite() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let pool = common::db::connect_sqlite_file(&dir.path().join("test.db"))
        .await
        .unwrap();
    Some((
        Arc::new(adapter::identity::IdentitySqliteStore::new(pool)),
        Box::new(dir),
    ))
}
// db:sqlite:end

// db:postgres:begin
async fn postgres() -> Fixture {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        eprintln!("TEST_POSTGRES_URL not set: skipping Postgres contract test");
        return None;
    };
    let pool = common::db::connect_postgres(&url).await.unwrap();
    Some((
        Arc::new(adapter::identity::IdentityPostgresStore::new(pool)),
        Box::new(()),
    ))
}
// db:postgres:end

// db:libsql:begin
async fn libsql() -> Fixture {
    let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
        eprintln!("LIBSQL_TEST_URL not set: skipping libSQL contract test");
        return None;
    };
    let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").ok();
    let db = common::db::connect_libsql(&url, token.as_deref(), true)
        .await
        .unwrap();
    Some((
        Arc::new(adapter::identity::IdentityLibsqlStore::new(db)),
        Box::new(()),
    ))
}
// db:libsql:end

fn user(roles: &[&str]) -> User {
    let id = UserId::generate();
    User::new(
        id,
        Email::parse(&format!("{}@example.es", id.as_uuid())).unwrap(),
        Locale::parse("es-ES").unwrap(),
        "$argon2id$not-a-real-hash".into(),
        roles.iter().map(|r| RoleName::parse(r).unwrap()).collect(),
    )
}

fn record(user: &User, family: Uuid, expires_at: i64) -> RefreshRecord {
    RefreshRecord {
        token_hash: Uuid::now_v7().as_bytes().to_vec(),
        family,
        user_id: user.id(),
        expires_at,
    }
}

const NOW: i64 = 1_800_000_000;

async fn user_round_trips_with_roles(store: Arc<dyn Store>) {
    let u = user(&["staff", "editor"]);
    store.create(&u).await.unwrap();
    assert_eq!(store.by_id(u.id()).await.unwrap().as_ref(), Some(&u));
    assert_eq!(store.by_email(u.email()).await.unwrap().as_ref(), Some(&u));
    assert_eq!(store.by_id(UserId::generate()).await.unwrap(), None);
}

async fn duplicate_email_is_rejected(store: Arc<dyn Store>) {
    let u = user(&[]);
    store.create(&u).await.unwrap();
    let twin = User::new(
        UserId::generate(),
        u.email().clone(),
        u.locale().clone(),
        "h".into(),
        vec![],
    );
    assert!(matches!(
        store.create(&twin).await,
        Err(IdentityError::EmailTaken)
    ));
}

async fn token_rotates_once_then_reuse_revokes_the_family(store: Arc<dyn Store>) {
    let u = user(&[]);
    store.create(&u).await.unwrap();
    let family = Uuid::now_v7();
    let (first, second) = (record(&u, family, NOW + 60), record(&u, family, NOW + 60));
    store.insert(&first).await.unwrap();
    store.insert(&second).await.unwrap();

    let rotated = store.consume(&first.token_hash, NOW).await.unwrap();
    assert_eq!(
        rotated,
        Consumed::Rotated {
            user_id: u.id(),
            family
        }
    );
    // Presenting it again is treated as theft: the whole family dies.
    assert_eq!(
        store.consume(&first.token_hash, NOW).await.unwrap(),
        Consumed::Reused
    );
    assert_eq!(
        store.consume(&second.token_hash, NOW).await.unwrap(),
        Consumed::Unknown
    );
}

async fn expired_and_unknown_tokens_are_refused(store: Arc<dyn Store>) {
    let u = user(&[]);
    store.create(&u).await.unwrap();
    let expired = record(&u, Uuid::now_v7(), NOW - 1);
    store.insert(&expired).await.unwrap();
    assert_eq!(
        store.consume(&expired.token_hash, NOW).await.unwrap(),
        Consumed::Unknown
    );
    assert_eq!(
        store.consume(b"never issued", NOW).await.unwrap(),
        Consumed::Unknown
    );
}

async fn revoke_user_kills_all_their_tokens(store: Arc<dyn Store>) {
    let (u, other) = (user(&[]), user(&[]));
    store.create(&u).await.unwrap();
    store.create(&other).await.unwrap();
    let (mine, theirs) = (
        record(&u, Uuid::now_v7(), NOW + 60),
        record(&other, Uuid::now_v7(), NOW + 60),
    );
    store.insert(&mine).await.unwrap();
    store.insert(&theirs).await.unwrap();

    store.revoke_user(u.id()).await.unwrap();
    assert_eq!(
        store.consume(&mine.token_hash, NOW).await.unwrap(),
        Consumed::Unknown
    );
    assert!(matches!(
        store.consume(&theirs.token_hash, NOW).await.unwrap(),
        Consumed::Rotated { .. }
    ));
}

/// Two requests racing with the same refresh token must not both succeed.
async fn concurrent_consume_rotates_exactly_once(store: Arc<dyn Store>) {
    let u = user(&[]);
    store.create(&u).await.unwrap();
    let rec = record(&u, Uuid::now_v7(), NOW + 60);
    store.insert(&rec).await.unwrap();

    let start = Arc::new(tokio::sync::Barrier::new(20));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..20 {
        let (store, start, hash) = (store.clone(), start.clone(), rec.token_hash.clone());
        tasks.spawn(async move {
            start.wait().await;
            store.consume(&hash, NOW).await.unwrap()
        });
    }
    let outcomes = tasks.join_all().await;
    let rotated = outcomes
        .iter()
        .filter(|o| matches!(o, Consumed::Rotated { .. }))
        .count();
    assert_eq!(rotated, 1, "{outcomes:?}");
}

/// Sign-out: the presented token's whole family dies, used tokens
/// included, and another login of the same user survives.
async fn revoke_family_ends_one_login_only(store: Arc<dyn Store>) {
    let u = user(&[]);
    store.create(&u).await.unwrap();
    let (this_login, other_login) = (Uuid::now_v7(), Uuid::now_v7());
    let used = record(&u, this_login, NOW + 60);
    let current = record(&u, this_login, NOW + 60);
    let elsewhere = record(&u, other_login, NOW + 60);
    for r in [&used, &current, &elsewhere] {
        store.insert(r).await.unwrap();
    }
    assert!(matches!(
        store.consume(&used.token_hash, NOW).await.unwrap(),
        Consumed::Rotated { .. }
    ));

    // The client signs out presenting its OLD (already used) token.
    store.revoke_family(&used.token_hash).await.unwrap();
    assert_eq!(
        store.consume(&current.token_hash, NOW).await.unwrap(),
        Consumed::Unknown,
        "a token descended from the same login must be revoked too"
    );
    assert_eq!(
        store.consume(&used.token_hash, NOW).await.unwrap(),
        Consumed::Unknown
    );
    assert!(matches!(
        store.consume(&elsewhere.token_hash, NOW).await.unwrap(),
        Consumed::Rotated { .. }
    ));
}

async fn revoke_family_of_unknown_token_is_a_no_op(store: Arc<dyn Store>) {
    let u = user(&[]);
    store.create(&u).await.unwrap();
    let rec = record(&u, Uuid::now_v7(), NOW + 60);
    store.insert(&rec).await.unwrap();
    store.revoke_family(b"never issued").await.unwrap();
    store.revoke_family(b"never issued").await.unwrap();
    assert!(matches!(
        store.consume(&rec.token_hash, NOW).await.unwrap(),
        Consumed::Rotated { .. }
    ));
}

// --- Use cases on every backend: bootstrap, me, revoke -------------------

fn identity_over(store: &Arc<dyn Store>, dir: &tempfile::TempDir) -> Application {
    let signer =
        TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), "iss", "aud").unwrap();
    Application::new(Outputs {
        notes: Arc::new(NoteMemoryRepository::default()),
        note_read: Arc::new(NoteMemoryRepository::default()),
        files: Arc::new(FileMemoryRepository::default()),
        file_read: Arc::new(FileMemoryRepository::default()),
        organizations: Arc::<OrganizationMemoryRepository>::default(),
        organizations_read: Arc::<OrganizationMemoryRepository>::default(),
        activities: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        activities_read: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        storage: Arc::new(StorageMemory::new()),
        clock: Arc::new(SystemClock),
        identity: IdentityOutputs {
            users: store.clone(),
            refresh: store.clone(),
            hasher: Arc::new(PasswordHasherArgon2),
            signer: Arc::new(signer),
            random: Arc::new(RandomBytesOs),
            tokens: TokenConfig::default(),
        },
    })
}

fn bootstrap(email: &str, password: &str) -> BootstrapAdmin {
    BootstrapAdmin {
        email: Email::parse(email).unwrap(),
        password: PlainPassword::parse(password.into()).unwrap(),
        locale: Locale::parse("es").unwrap(),
    }
}

async fn bootstrap_admin_creates_once_and_never_resets(store: Arc<dyn Store>) {
    let dir = tempfile::tempdir().unwrap();
    let identity = identity_over(&store, &dir);
    let email = format!("admin-{}@example.es", Uuid::now_v7());

    assert!(
        identity
            .command
            .bootstrap_admin
            .handle(bootstrap(&email, "first password here"))
            .await
            .unwrap()
    );
    let admin = store
        .by_email(&Email::parse(&email).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(admin.roles(), [RoleName::parse("admin").unwrap()]);

    // Second start, with a different password in the environment: nothing
    // changes, and the original password still works.
    assert!(
        !identity
            .command
            .bootstrap_admin
            .handle(bootstrap(&email, "another password!!"))
            .await
            .unwrap()
    );
    assert!(
        identity
            .command
            .password_grant
            .handle(PasswordGrant {
                username: String::from(&email),
                password: "first password here".into()
            })
            .await
            .is_ok()
    );
    assert!(matches!(
        identity
            .command
            .password_grant
            .handle(PasswordGrant {
                username: String::from(&email),
                password: "another password!!".into()
            })
            .await,
        Err(IdentityError::InvalidCredentials)
    ));
}

async fn bootstrap_admin_leaves_an_existing_user_alone(store: Arc<dyn Store>) {
    let dir = tempfile::tempdir().unwrap();
    let identity = identity_over(&store, &dir);
    let existing = user(&["member"]);
    store.create(&existing).await.unwrap();
    assert!(
        !identity
            .command
            .bootstrap_admin
            .handle(bootstrap(existing.email().as_str(), "whatever password"))
            .await
            .unwrap()
    );
    let after = store.by_id(existing.id()).await.unwrap().unwrap();
    assert_eq!(after, existing, "no role added, no password reset");
}

async fn me_shows_stored_roles_and_hides_disabled_users(store: Arc<dyn Store>) {
    let dir = tempfile::tempdir().unwrap();
    let identity = identity_over(&store, &dir);
    let active = user(&["member", "admin"]);
    store.create(&active).await.unwrap();
    let me = identity
        .query
        .get_me
        .handle(GetMe {
            user_id: active.id(),
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(me.id, active.id());
    assert_eq!(&me.email, active.email());
    assert_eq!(me.roles, active.roles());

    let off = User::rehydrate(
        UserId::generate(),
        Email::parse(&format!("off-{}@example.es", Uuid::now_v7())).unwrap(),
        Locale::parse("es").unwrap(),
        "h".into(),
        vec![],
        true,
    );
    store.create(&off).await.unwrap();
    assert_eq!(
        identity
            .query
            .get_me
            .handle(GetMe { user_id: off.id() })
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        identity
            .query
            .get_me
            .handle(GetMe {
                user_id: UserId::generate()
            })
            .await
            .unwrap(),
        None
    );
}

async fn revoke_signs_out_the_login(store: Arc<dyn Store>) {
    let dir = tempfile::tempdir().unwrap();
    let identity = identity_over(&store, &dir);
    let email = format!("ana-{}@example.es", Uuid::now_v7());
    identity
        .command
        .create_user
        .handle(CreateUser {
            id: UserId::generate(),
            email: Email::parse(&email).unwrap(),
            locale: Locale::parse("es").unwrap(),
            password: PlainPassword::parse("correct horse battery".into()).unwrap(),
            roles: vec![],
        })
        .await
        .unwrap();
    let laptop = identity
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from(&email),
            password: "correct horse battery".into(),
        })
        .await
        .unwrap();
    let phone = identity
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from(&email),
            password: "correct horse battery".into(),
        })
        .await
        .unwrap();
    let rotated = identity
        .command
        .refresh_grant
        .handle(RefreshGrant {
            refresh_token: String::from(&laptop.refresh_token),
        })
        .await
        .unwrap();

    identity
        .command
        .revoke
        .handle(Revoke {
            refresh_token: String::from(&laptop.refresh_token),
        })
        .await
        .unwrap();
    identity
        .command
        .revoke
        .handle(Revoke {
            refresh_token: String::from(&laptop.refresh_token),
        })
        .await
        .unwrap(); // twice: fine
    identity
        .command
        .revoke
        .handle(Revoke {
            refresh_token: String::from("not a token at all"),
        })
        .await
        .unwrap();
    assert!(matches!(
        identity
            .command
            .refresh_grant
            .handle(RefreshGrant {
                refresh_token: String::from(&rotated.refresh_token)
            })
            .await,
        Err(IdentityError::InvalidRefreshToken)
    ));
    assert!(
        identity
            .command
            .refresh_grant
            .handle(RefreshGrant {
                refresh_token: String::from(&phone.refresh_token)
            })
            .await
            .is_ok()
    );
}

macro_rules! contract_suite {
    ($backend:ident: $($case:ident),+ $(,)?) => {
        mod $backend {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $case() {
                    if let Some((store, _guard)) = super::$backend().await {
                        super::$case(store).await;
                    }
                }
            )+
        }
    };
}

macro_rules! all_backends {
    ($($backend:ident),+) => {
        $(contract_suite!($backend:
            user_round_trips_with_roles,
            duplicate_email_is_rejected,
            token_rotates_once_then_reuse_revokes_the_family,
            expired_and_unknown_tokens_are_refused,
            revoke_user_kills_all_their_tokens,
            concurrent_consume_rotates_exactly_once,
            revoke_family_ends_one_login_only,
            revoke_family_of_unknown_token_is_a_no_op,
            bootstrap_admin_creates_once_and_never_resets,
            bootstrap_admin_leaves_an_existing_user_alone,
            me_shows_stored_roles_and_hides_disabled_users,
            revoke_signs_out_the_login,
        );)+
    };
}

all_backends!(memory);
// db:sqlite:begin
all_backends!(sqlite);
// db:sqlite:end
// db:postgres:begin
all_backends!(postgres);
// db:postgres:end
// db:libsql:begin
all_backends!(libsql);
// db:libsql:end
