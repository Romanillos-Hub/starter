//! What a route open to people without an account is built from: the
//! `AuthViewer` extractor, `jsonapi::layer`, and a rate limit for its `POST`
//! alone. The template has no such route, so this one is the test's own, put
//! together as `port::http::router` does it.
use std::sync::Arc;

use adapter::token_signer_ed25519::TokenSignerEd25519;
use app::access_token_signer::AccessTokenSigner;
use axum::{
    Router,
    body::Body,
    extract::FromRef,
    http::{Method, Request, StatusCode, header},
    response::Response,
    routing::{get, post},
};
use common::{
    auth::{AuthViewer, Authenticator, JwtAuthenticator, Viewer},
    clock::SystemClock,
    jsonapi,
    rate_limit::RateLimit,
};
use domain::{
    UserId,
    identity::{Email, Locale, RoleName, User},
};
use http_body_util::BodyExt as _;
use tower::ServiceExt as _;

const ISSUER: &str = "http://starter.test";
const AUDIENCE: &str = "starter";

#[derive(Clone)]
struct TestState(Arc<dyn Authenticator>);

impl FromRef<TestState> for Arc<dyn Authenticator> {
    fn from_ref(state: &TestState) -> Self {
        state.0.clone()
    }
}

struct World {
    router: Router,
    signer: TokenSignerEd25519,
    _dir: tempfile::TempDir,
}

fn signer(dir: &tempfile::TempDir) -> TokenSignerEd25519 {
    TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), ISSUER, AUDIENCE).unwrap()
}

/// `GET /api/board` says who is reading; anyone may `POST` to it, twice a
/// minute.
fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let signer = signer(&dir);
    let auth = JwtAuthenticator::new(signer.public_key_pem().as_bytes(), ISSUER, AUDIENCE).unwrap();
    let read = |AuthViewer(viewer): AuthViewer| async move {
        match viewer {
            Viewer::Anonymous => "anonymous".to_owned(),
            Viewer::SignedIn(actor) => format!("{} admin={}", actor.id, viewer.is_admin()),
        }
    };
    let limit = RateLimit::new(2, Some("x-real-ip")).unwrap();
    let write = Router::new().route("/board", post(|| async { StatusCode::CREATED }));
    let routes = Router::new()
        .merge(limit.layer(write))
        .route("/board", get(read));
    let api = jsonapi::layer(routes).with_state(TestState(Arc::new(auth)));
    World {
        router: Router::new().nest("/api", api),
        signer,
        _dir: dir,
    }
}

fn person(role: &str) -> User {
    User::rehydrate(
        UserId::generate(),
        Email::parse("ana@example.es").unwrap(),
        Locale::parse("es").unwrap(),
        "h".into(),
        vec![RoleName::parse(role).unwrap()],
        false,
    )
}

/// A token for `user` that was good for a minute, `age` seconds ago.
fn bearer(signer: &TokenSignerEd25519, user: &User, age: i64) -> String {
    let now = app::Clock::now(&SystemClock).unix_timestamp();
    let token = AccessTokenSigner::sign(signer, user, now - age, 60).unwrap();
    format!("Bearer {token}")
}

impl World {
    async fn call(&self, method: Method, from: &str, authorization: Option<&str>) -> Response {
        let mut request = Request::builder()
            .method(method)
            .uri("/api/board")
            .header("x-real-ip", from);
        if let Some(value) = authorization {
            request = request.header(header::AUTHORIZATION, value);
        }
        let request = request.body(Body::empty()).unwrap();
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn read(&self, authorization: Option<&str>) -> (StatusCode, String) {
        let response = self.call(Method::GET, "203.0.113.1", authorization).await;
        // Whoever asked, and whatever the answer.
        let cache = &response.headers()[header::CACHE_CONTROL];
        assert_eq!(cache, "private, no-store", "{authorization:?}");
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }
}

#[tokio::test]
async fn a_reader_is_anonymous_only_without_a_token() {
    let w = world();
    assert_eq!(w.read(None).await, (StatusCode::OK, "anonymous".to_owned()));
    for (role, admin) in [("member", false), ("admin", true)] {
        let user = person(role);
        let (status, body) = w.read(Some(&bearer(&w.signer, &user, 0))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, format!("{} admin={admin}", user.id()));
    }
}

#[tokio::test]
async fn a_bad_token_is_refused_and_never_read_as_anonymous() {
    let w = world();
    let admin = person("admin");
    let other_dir = tempfile::tempdir().unwrap();
    let valid = bearer(&w.signer, &admin, 0);
    for authorization in [
        bearer(&w.signer, &admin, 3600),        // expired
        bearer(&signer(&other_dir), &admin, 0), // another key
        valid.replace("Bearer", "Basic"),
        "Bearer not-a-jwt".to_owned(),
        "Bearer".to_owned(),
        String::new(),
    ] {
        let (status, body) = w.read(Some(&authorization)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization:?}");
        assert!(body.contains("unauthenticated"), "{body}");
    }
}

#[tokio::test]
async fn public_writes_have_a_limit_per_address_that_reads_do_not_spend() {
    let w = world();
    let write =
        async |from, authorization: Option<&str>| w.call(Method::POST, from, authorization).await;
    let (ana, eva) = ("203.0.113.1", "203.0.113.2");
    assert_eq!(write(ana, None).await.status(), StatusCode::CREATED);
    assert_eq!(write(ana, None).await.status(), StatusCode::CREATED);
    let refused = write(ana, None).await;
    assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(refused.headers().contains_key(header::RETRY_AFTER));
    // Making up a token is no way around it.
    let made_up = write(ana, Some("Bearer made-up")).await;
    assert_eq!(made_up.status(), StatusCode::TOO_MANY_REQUESTS);
    // The path split in two routers is still one: any other method is a 405.
    let put = w.call(Method::PUT, eva, None).await;
    assert_eq!(put.status(), StatusCode::METHOD_NOT_ALLOWED);
    // Others may still write, and everyone read.
    assert_eq!(write(eva, None).await.status(), StatusCode::CREATED);
    for _ in 0..5 {
        assert_eq!(w.read(None).await.0, StatusCode::OK);
    }
}
