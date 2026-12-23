//! The OAuth flows end to end: real Argon2, real Ed25519 signatures, a
//! controllable clock, the in-memory store.
use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};

use adapter::{activity::ActivityMemoryRepository, organization::OrganizationMemoryRepository};
use adapter::{
    file::FileMemoryRepository,
    identity::IdentityMemoryStore,
    note::NoteMemoryRepository,
    password_hasher_argon2::PasswordHasherArgon2,
    random_bytes_os::RandomBytesOs,
    storage::StorageMemory,
    token_signer_ed25519::{AccessClaims, TokenSignerEd25519},
};
use app::{
    Application, Clock, IdentityOutputs, Outputs,
    access_token_signer::AccessTokenSigner,
    command::{CreateUser, PasswordGrant, RefreshGrant, RevokeAll},
    token_issuer::TokenConfig,
};
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{
    auth::JwtAuthenticator,
    file::{DEFAULT_MAX_UPLOAD_BYTES, LinkSigner},
};
use domain::{UserId, identity::*};
use http_body_util::BodyExt;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use port::http::{file::FileHttpConfig, identity::oauth_router, router};
use time::OffsetDateTime;
use tower::ServiceExt;

const ISSUER: &str = "https://booking.hub.test";
const AUDIENCE: &str = "booking";
const PASSWORD: &str = "correct horse battery staple";

struct TestClock(AtomicI64);

fn unix_now() -> i64 {
    common::clock::SystemClock.now().unix_timestamp()
}

impl Clock for TestClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(self.0.load(Ordering::SeqCst)).unwrap()
    }
}

struct World {
    app: Arc<Application>,
    store: Arc<IdentityMemoryStore>,
    clock: Arc<TestClock>,
    public_key_pem: String,
    dir: tempfile::TempDir,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let signer =
        TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), ISSUER, AUDIENCE)
            .unwrap();
    let public_key_pem = signer.public_key_pem().to_owned();
    let store = Arc::new(IdentityMemoryStore::default());
    let clock = Arc::new(TestClock(AtomicI64::new(unix_now())));
    let app = Arc::new(Application::new(Outputs {
        notes: Arc::new(NoteMemoryRepository::default()),
        note_read: Arc::new(NoteMemoryRepository::default()),
        files: Arc::new(FileMemoryRepository::default()),
        file_read: Arc::new(FileMemoryRepository::default()),
        organizations: Arc::<OrganizationMemoryRepository>::default(),
        organizations_read: Arc::<OrganizationMemoryRepository>::default(),
        activities: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        activities_read: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        storage: Arc::new(StorageMemory::new()),
        clock: clock.clone(),
        identity: IdentityOutputs {
            users: store.clone(),
            refresh: store.clone(),
            hasher: Arc::new(PasswordHasherArgon2),
            signer: Arc::new(signer),
            random: Arc::new(RandomBytesOs),
            tokens: TokenConfig::default(),
        },
    }));
    World {
        app,
        store,
        clock,
        public_key_pem,
        dir,
    }
}

async fn ana(world: &World, roles: &[&str]) -> UserId {
    let id = UserId::generate();
    world
        .app
        .command
        .create_user
        .handle(CreateUser {
            id,
            email: Email::parse("ana@example.es").unwrap(),
            locale: Locale::parse("es").unwrap(),
            password: PlainPassword::parse(PASSWORD.into()).unwrap(),
            roles: roles.iter().map(|r| RoleName::parse(r).unwrap()).collect(),
        })
        .await
        .unwrap();
    id
}

/// Verify exactly as a hub API would: public key only, pinned algorithm,
/// issuer and audience required.
fn verify(world: &World, access_token: &str) -> AccessClaims {
    let mut validation = Validation::new(Algorithm::EdDSA);
    validation.set_issuer(&[ISSUER]);
    validation.set_audience(&[AUDIENCE]);
    let key = DecodingKey::from_ed_pem(world.public_key_pem.as_bytes()).unwrap();
    jsonwebtoken::decode::<AccessClaims>(access_token, &key, &validation)
        .unwrap()
        .claims
}

#[tokio::test]
async fn password_grant_issues_a_verifiable_token_with_roles() {
    let w = world();
    let id = ana(&w, &["staff"]).await;

    // Email matching is case-insensitive.
    let pair = w
        .app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from("Ana@Example.es"),
            password: PASSWORD.into(),
        })
        .await
        .unwrap();
    let claims = verify(&w, &pair.access_token);
    assert_eq!(claims.sub, id);
    assert_eq!(claims.roles, vec!["staff"]);
    assert_eq!(claims.exp - claims.iat, 600);
    assert_eq!(pair.expires_in, 600);
}

#[tokio::test]
async fn every_credential_failure_looks_the_same() {
    let w = world();
    ana(&w, &[]).await;
    let disabled = User::rehydrate(
        UserId::generate(),
        Email::parse("off@example.es").unwrap(),
        Locale::parse("es").unwrap(),
        app::password_hasher::PasswordHasher::hash(&PasswordHasherArgon2, PASSWORD),
        vec![],
        true,
    );
    w.store.create(&disabled).await.unwrap();

    for (username, password) in [
        ("ana@example.es", "wrong password here"),
        ("nobody@example.es", PASSWORD),
        ("not an email", PASSWORD),
        ("off@example.es", PASSWORD),
    ] {
        let res = w
            .app
            .command
            .password_grant
            .handle(PasswordGrant {
                username: String::from(username),
                password: password.into(),
            })
            .await;
        assert!(
            matches!(res, Err(IdentityError::InvalidCredentials)),
            "{username}"
        );
    }
}

#[tokio::test]
async fn refresh_rotates_and_reuse_logs_the_family_out() {
    let w = world();
    ana(&w, &[]).await;
    let first = w
        .app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from("ana@example.es"),
            password: PASSWORD.into(),
        })
        .await
        .unwrap();

    let second = w
        .app
        .command
        .refresh_grant
        .handle(RefreshGrant {
            refresh_token: String::from(&first.refresh_token),
        })
        .await
        .unwrap();
    assert_ne!(first.refresh_token, second.refresh_token);
    verify(&w, &second.access_token);

    // The old token is replayed (a thief, or a confused client).
    let replay = w
        .app
        .command
        .refresh_grant
        .handle(RefreshGrant {
            refresh_token: String::from(&first.refresh_token),
        })
        .await;
    assert!(matches!(replay, Err(IdentityError::InvalidRefreshToken)));
    // ...which also kills the token that was legitimately issued after it.
    let after = w
        .app
        .command
        .refresh_grant
        .handle(RefreshGrant {
            refresh_token: String::from(&second.refresh_token),
        })
        .await;
    assert!(matches!(after, Err(IdentityError::InvalidRefreshToken)));
}

#[tokio::test]
async fn refresh_token_expires() {
    let w = world();
    ana(&w, &[]).await;
    let pair = w
        .app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from("ana@example.es"),
            password: PASSWORD.into(),
        })
        .await
        .unwrap();
    w.clock.0.fetch_add(
        TokenConfig::default().refresh_ttl_secs + 1,
        Ordering::SeqCst,
    );
    let res = w
        .app
        .command
        .refresh_grant
        .handle(RefreshGrant {
            refresh_token: String::from(&pair.refresh_token),
        })
        .await;
    assert!(matches!(res, Err(IdentityError::InvalidRefreshToken)));
}

#[tokio::test]
async fn revoke_all_ends_every_session() {
    let w = world();
    let id = ana(&w, &[]).await;
    let pair = w
        .app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from("ana@example.es"),
            password: PASSWORD.into(),
        })
        .await
        .unwrap();
    w.app
        .command
        .revoke_all
        .handle(RevokeAll { user_id: id })
        .await
        .unwrap();
    let res = w
        .app
        .command
        .refresh_grant
        .handle(RefreshGrant {
            refresh_token: String::from(&pair.refresh_token),
        })
        .await;
    assert!(matches!(res, Err(IdentityError::InvalidRefreshToken)));
}

#[tokio::test]
async fn signing_key_is_created_once_and_private() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data/auth.key");
    let first = TokenSignerEd25519::load_or_generate(&path, ISSUER, AUDIENCE).unwrap();
    let again = TokenSignerEd25519::load_or_generate(&path, ISSUER, AUDIENCE).unwrap();
    assert_eq!(first.public_key_pem(), again.public_key_pem());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

async fn post_token(w: &World, form: &str) -> (StatusCode, Option<String>, serde_json::Value) {
    let req = Request::builder()
        .method("POST")
        .uri("/oauth/token")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(form.to_owned()))
        .unwrap();
    let res = oauth_router(w.app.clone()).oneshot(req).await.unwrap();
    let status = res.status();
    let cache = res
        .headers()
        .get(header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap().to_owned());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, cache, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn token_endpoint_speaks_oauth() {
    let w = world();
    ana(&w, &["staff"]).await;

    let form =
        "grant_type=password&username=ana%40example.es&password=correct+horse+battery+staple";
    let (status, cache, body) = post_token(&w, form).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in"], 600);
    verify(&w, body["access_token"].as_str().unwrap());

    let refresh = format!(
        "grant_type=refresh_token&refresh_token={}",
        body["refresh_token"].as_str().unwrap()
    );
    let (status, _, body) = post_token(&w, &refresh).await;
    assert_eq!(status, StatusCode::OK);
    verify(&w, body["access_token"].as_str().unwrap());

    let (status, cache, body) = post_token(
        &w,
        "grant_type=password&username=ana%40example.es&password=nope",
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_grant"))
    );
    assert_eq!(cache.as_deref(), Some("no-store"));

    let (status, _, body) = post_token(&w, "grant_type=client_credentials").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("unsupported_grant_type"))
    );

    let (status, _, body) = post_token(&w, "grant_type=password&username=ana%40example.es").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_request"))
    );
}

// --- POST /oauth/revoke (RFC 7009) ------------------------------------------

async fn post_form(w: &World, path: &str, form: &str) -> (StatusCode, Option<String>, String) {
    let req = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(form.to_owned()))
        .unwrap();
    let res = oauth_router(w.app.clone()).oneshot(req).await.unwrap();
    let status = res.status();
    let cache = res
        .headers()
        .get(header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap().to_owned());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, cache, String::from_utf8(bytes.to_vec()).unwrap())
}

#[tokio::test]
async fn revoke_endpoint_signs_out_the_whole_login() {
    let w = world();
    ana(&w, &[]).await;
    let login =
        "grant_type=password&username=ana%40example.es&password=correct+horse+battery+staple";
    let (_, _, laptop) = post_token(&w, login).await;
    let (_, _, phone) = post_token(&w, login).await;
    let first = laptop["refresh_token"].as_str().unwrap();
    // The laptop refreshes once; then signs out presenting its newest token.
    let (_, _, rotated) = post_token(
        &w,
        &format!("grant_type=refresh_token&refresh_token={first}"),
    )
    .await;
    let newest = rotated["refresh_token"].as_str().unwrap();

    let (status, cache, body) = post_form(
        &w,
        "/oauth/revoke",
        &format!("token={newest}&token_type_hint=refresh_token"),
    )
    .await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, ""));
    assert_eq!(cache.as_deref(), Some("no-store"));

    for token in [first, newest] {
        let (status, _, body) = post_token(
            &w,
            &format!("grant_type=refresh_token&refresh_token={token}"),
        )
        .await;
        assert_eq!(
            (status, body["error"].as_str()),
            (StatusCode::BAD_REQUEST, Some("invalid_grant"))
        );
    }
    // The phone's login is another family and keeps working.
    let phone_refresh = format!(
        "grant_type=refresh_token&refresh_token={}",
        phone["refresh_token"].as_str().unwrap()
    );
    assert_eq!(post_token(&w, &phone_refresh).await.0, StatusCode::OK);

    // Offline verification: the access token issued before sign-out still
    // verifies until it expires (at most access_ttl_secs).
    verify(&w, rotated["access_token"].as_str().unwrap());
}

#[tokio::test]
async fn revoke_endpoint_answers_200_for_tokens_it_does_not_know() {
    let w = world();
    for form in [
        "token=never-issued",
        "token=never-issued&token_type_hint=access_token",
        "token=",
    ] {
        let (status, _, body) = post_form(&w, "/oauth/revoke", form).await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, ""), "{form}");
    }
}

#[tokio::test]
async fn revoke_endpoint_rejects_a_malformed_request() {
    let w = world();
    for form in ["", "token_type_hint=refresh_token", "tok=x"] {
        let (status, cache, body) = post_form(&w, "/oauth/revoke", form).await;
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            (status, body["error"].as_str()),
            (StatusCode::BAD_REQUEST, Some("invalid_request")),
            "{form}"
        );
        assert_eq!(cache.as_deref(), Some("no-store"));
    }
}

// --- GET /api/me -------------------------------------------------------------

async fn get_me(w: &World, authorization: Option<&str>) -> (StatusCode, serde_json::Value) {
    // The real JSON API router, as the server nests it, over memory adapters.
    let auth = JwtAuthenticator::new(w.public_key_pem.as_bytes(), ISSUER, AUDIENCE).unwrap();
    let files = FileHttpConfig::new(LinkSigner::derive(b"k", "files"), DEFAULT_MAX_UPLOAD_BYTES);
    let no_limit = common::rate_limit::RateLimit::new(0, None).unwrap();
    let app = axum::Router::new().nest(
        "/api",
        router(w.app.clone(), Arc::new(auth), files, &no_limit),
    );
    let mut req = Request::builder().uri("/api/me");
    if let Some(value) = authorization {
        req = req.header(header::AUTHORIZATION, value);
    }
    let res = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn me_returns_the_caller() {
    let w = world();
    let id = ana(&w, &["member", "admin"]).await;
    let pair = w
        .app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from("ana@example.es"),
            password: PASSWORD.into(),
        })
        .await
        .unwrap();
    let (status, body) = get_me(&w, Some(&format!("Bearer {}", pair.access_token))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({ "data": {
            "type": "users",
            "id": id,
            "attributes": {
                "email": "ana@example.es",
                "roles": ["admin", "member"],
            },
        } })
    );
}

#[tokio::test]
async fn me_without_a_valid_token_is_401() {
    let w = world();
    ana(&w, &[]).await;
    let pair = w
        .app
        .command
        .password_grant
        .handle(PasswordGrant {
            username: String::from("ana@example.es"),
            password: PASSWORD.into(),
        })
        .await
        .unwrap();
    // A token from another project (another key, same claims).
    let other_dir = tempfile::tempdir().unwrap();
    let other = TokenSignerEd25519::load_or_generate(&other_dir.path().join("k"), ISSUER, AUDIENCE)
        .unwrap();
    let user = w
        .store
        .by_email(&Email::parse("ana@example.es").unwrap())
        .await
        .unwrap()
        .unwrap();
    let forged = AccessTokenSigner::sign(&other, &user, unix_now(), 60).unwrap();
    let sign = AccessTokenSigner::sign;
    let real_key = w.dir.path().join("auth.key");
    let wrong_audience_signer =
        TokenSignerEd25519::load_or_generate(&real_key, ISSUER, "other-project").unwrap();
    let wrong_audience = sign(&wrong_audience_signer, &user, unix_now(), 60).unwrap();
    let real = TokenSignerEd25519::load_or_generate(&real_key, ISSUER, AUDIENCE).unwrap();
    let expired = sign(&real, &user, unix_now() - 3600, 60).unwrap();

    for authorization in [
        None,
        Some("Bearer".to_owned()),
        Some("Bearer not-a-jwt".to_owned()),
        Some(format!("Basic {}", pair.access_token)),
        Some(format!("Bearer {forged}")),
        Some(format!("Bearer {wrong_audience}")),
        Some(format!("Bearer {expired}")),
    ] {
        let (status, body) = get_me(&w, authorization.as_deref()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization:?}");
        assert_eq!(body["errors"][0]["code"], "unauthenticated");
    }
}

#[tokio::test]
async fn me_for_a_disabled_user_is_401_even_with_a_valid_token() {
    let w = world();
    let off = User::rehydrate(
        UserId::generate(),
        Email::parse("off@example.es").unwrap(),
        Locale::parse("es").unwrap(),
        "h".into(),
        vec![],
        true,
    );
    w.store.create(&off).await.unwrap();
    // Signed by the real key, as if issued before the account was disabled.
    let signer =
        TokenSignerEd25519::load_or_generate(&w.dir.path().join("auth.key"), ISSUER, AUDIENCE)
            .unwrap();
    let token = AccessTokenSigner::sign(&signer, &off, unix_now(), 60).unwrap();
    let (status, body) = get_me(&w, Some(&format!("Bearer {token}"))).await;
    assert_eq!(
        (status, body["errors"][0]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("unauthenticated"))
    );
}
