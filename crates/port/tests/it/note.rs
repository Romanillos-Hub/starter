//! Component tests through the HTTP port: the real router nested under
//! `/api` the way the server does it, real tokens from the identity
//! context, the in-memory repository, a controllable clock. Each test that
//! covers a scenario of `features/notes.feature` says so.
use common::auth::JwtAuthenticator;
use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};

use adapter::{file::FileMemoryRepository, note::NoteMemoryRepository, storage::StorageMemory};
use adapter::{
    identity::IdentityMemoryStore, password_hasher_argon2::PasswordHasherArgon2,
    random_bytes_os::RandomBytesOs, token_signer_ed25519::TokenSignerEd25519,
};
use app::{
    Application, Clock, IdentityOutputs, Outputs,
    command::{CreateUser, PasswordGrant},
    token_issuer::TokenConfig,
};
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::file::{DEFAULT_MAX_UPLOAD_BYTES, LinkSigner};
use domain::note::{NoteEvent, NoteId};
use domain::{
    UserId,
    file::FileId,
    identity::{Email, Locale, PlainPassword, RoleName},
};
use http_body_util::BodyExt;
use port::http::{file::FileHttpConfig, router};
use serde_json::{Value, json};
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

const ISSUER: &str = "http://starter.test";
const AUDIENCE: &str = "starter";
const PASSWORD: &str = "correct horse battery staple";

/// Moves only when a test says so, one second at a time.
struct TestClock(AtomicI64);

impl Clock for TestClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(self.0.load(Ordering::SeqCst)).unwrap()
    }
}

struct World {
    app: Router,
    notes: Arc<NoteMemoryRepository>,
    clock: Arc<TestClock>,
    application: Arc<Application>,
    _dir: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let signer =
            TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), ISSUER, AUDIENCE)
                .unwrap();
        let auth =
            JwtAuthenticator::new(signer.public_key_pem().as_bytes(), ISSUER, AUDIENCE).unwrap();
        let store = Arc::new(IdentityMemoryStore::default());
        let notes = Arc::new(NoteMemoryRepository::default());
        let clock = Arc::new(TestClock(AtomicI64::new(1_800_000_000)));
        let application = Arc::new(Application::new(Outputs {
            notes: notes.clone(),
            note_read: notes.clone(),
            files: Arc::new(FileMemoryRepository::default()),
            file_read: Arc::new(FileMemoryRepository::default()),
            storage: Arc::new(StorageMemory::new()),
            clock: clock.clone(),
            identity: IdentityOutputs {
                users: store.clone(),
                refresh: store,
                hasher: Arc::new(PasswordHasherArgon2),
                signer: Arc::new(signer),
                random: Arc::new(RandomBytesOs),
                tokens: TokenConfig::default(),
            },
        }));
        let files = FileHttpConfig::new(
            LinkSigner::derive(b"test signing key", "files"),
            DEFAULT_MAX_UPLOAD_BYTES,
        );
        let app = Router::new().nest("/api", router(application.clone(), Arc::new(auth), files));
        Self {
            app,
            notes,
            clock,
            application,
            _dir: dir,
        }
    }

    fn tick(&self) {
        self.clock.0.fetch_add(1, Ordering::SeqCst);
    }

    /// A new person with `role`, signed in: returns the bearer header value.
    async fn sign_in(&self, role: &str) -> String {
        let email = format!("{role}-{}@starter.test", Uuid::now_v7().simple());
        self.application
            .command
            .create_user
            .handle(CreateUser {
                id: UserId::generate(),
                email: Email::parse(&email).unwrap(),
                locale: Locale::parse("es").unwrap(),
                password: PlainPassword::parse(PASSWORD.into()).unwrap(),
                roles: vec![RoleName::parse(role).unwrap()],
            })
            .await
            .unwrap();
        let pair = self
            .application
            .command
            .password_grant
            .handle(PasswordGrant {
                username: String::from(&email),
                password: PASSWORD.into(),
            })
            .await
            .unwrap();
        format!("Bearer {}", pair.access_token)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        bearer: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Option<String>, Value) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(bearer) = bearer {
            req = req.header(header::AUTHORIZATION, bearer);
        }
        let req = match body {
            Some(json) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let location = res
            .headers()
            .get(header::LOCATION)
            .map(|v| v.to_str().unwrap().to_owned());
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, location, json)
    }

    /// Write a note and return its id.
    async fn write(&self, bearer: &str, title: &str, body: &str) -> NoteId {
        let id = NoteId::generate();
        let (status, _, _) = self
            .call(
                Method::POST,
                "/api/notes",
                Some(bearer),
                Some(json!({ "id": id, "title": title, "body": body })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        id
    }

    async fn list(&self, bearer: &str) -> Vec<Value> {
        let (status, _, body) = self
            .call(Method::GET, "/api/notes", Some(bearer), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        body["items"].as_array().unwrap().clone()
    }

    fn events_for(&self, id: NoteId) -> Vec<String> {
        self.notes
            .outbox()
            .into_iter()
            .filter(|e| e.payload["note_id"] == id.to_string().as_str())
            .map(|e| e.name)
            .collect()
    }
}

fn titles(notes: &[Value]) -> Vec<&str> {
    notes.iter().map(|n| n["title"].as_str().unwrap()).collect()
}

// scenario: notes / Escribo una nota
#[tokio::test]
async fn writing_a_note_answers_201_with_its_location() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = NoteId::generate();
    let (status, location, _) = w
        .call(
            Method::POST,
            "/api/notes",
            Some(&ana),
            Some(json!({ "id": id, "title": "  Lista de la compra ", "body": "Pan y aceite" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(location, Some(format!("/notes/{id}")));
    let list = w.list(&ana).await;
    assert_eq!(
        titles(&list),
        ["Lista de la compra"],
        "the title is trimmed"
    );
    assert_eq!(list[0]["body"], "Pan y aceite");
    assert_eq!(w.events_for(id), [NoteEvent::WRITTEN]);
}

// scenario: notes / Veo mis notas, la última que he editado primero
#[tokio::test]
async fn the_list_shows_my_notes_most_recently_edited_first() {
    let w = World::new();
    let (ana, bea) = (w.sign_in("member").await, w.sign_in("member").await);
    let monday = w.write(&ana, "Lunes", "").await;
    w.tick();
    w.write(&ana, "Martes", "").await;
    w.tick();
    w.write(&bea, "De otra persona", "").await;
    w.tick();
    let (status, _, _) = w
        .call(
            Method::PUT,
            &format!("/api/notes/{monday}"),
            Some(&ana),
            Some(json!({ "title": "Lunes", "body": "editada" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(titles(&w.list(&ana).await), ["Lunes", "Martes"]);
}

// scenario: notes / Si tengo muchas notas, las veo por partes
#[tokio::test]
async fn the_cursor_of_a_page_leads_to_the_next_until_there_is_none() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    for n in 0..51 {
        // Several notes share each second.
        if n % 4 == 0 {
            w.tick();
        }
        w.write(&ana, &format!("Nota {n}"), "").await;
    }
    let get = async |query: &str| {
        let path = format!("/api/notes{query}");
        let (status, _, page) = w.call(Method::GET, &path, Some(&ana), None).await;
        assert_eq!(status, StatusCode::OK);
        page
    };

    let first = get("").await;
    assert_eq!(first["items"].as_array().unwrap().len(), 50, "the default");
    let cursor = first["nextCursor"].as_str().unwrap();
    let last = get(&format!("?cursor={cursor}")).await;
    assert_eq!(titles(last["items"].as_array().unwrap()), ["Nota 0"]);
    assert!(last.get("nextCursor").is_none(), "absent, not null");

    let two = get("?limit=2").await;
    assert_eq!(two["items"].as_array().unwrap().len(), 2);
    let all = get("?limit=100000").await;
    assert_eq!(all["items"].as_array().unwrap().len(), 51);
}

// scenario: notes / Leo una de mis notas
#[tokio::test]
async fn reading_a_note_shows_every_field() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Ideas", "Una por línea").await;
    let (status, _, note) = w
        .call(Method::GET, &format!("/api/notes/{id}"), Some(&ana), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let owner = w.list(&ana).await[0]["ownerId"].clone();
    assert_eq!(
        note,
        json!({
            "id": id,
            "title": "Ideas",
            "body": "Una por línea",
            "ownerId": owner,
            "createdAt": "2027-01-15T08:00:00Z",
            "updatedAt": "2027-01-15T08:00:00Z",
        })
    );
}

// scenario: notes / Edito una de mis notas
#[tokio::test]
async fn editing_a_note_replaces_title_and_body() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Borrador", "").await;
    w.tick();
    let path = format!("/api/notes/{id}");
    let (status, _, body) = w
        .call(
            Method::PUT,
            &path,
            Some(&ana),
            Some(json!({ "title": " Versión final ", "body": "Lista" })),
        )
        .await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
    let (_, _, note) = w.call(Method::GET, &path, Some(&ana), None).await;
    assert_eq!(
        (note["title"].as_str(), note["body"].as_str()),
        (Some("Versión final"), Some("Lista"))
    );
    assert!(note["updatedAt"].as_str() > note["createdAt"].as_str());
    assert_eq!(w.events_for(id), [NoteEvent::WRITTEN, NoteEvent::EDITED]);
}

// scenario: notes / Borro una de mis notas
#[tokio::test]
async fn deleting_a_note_makes_it_disappear() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Para tirar", "").await;
    let path = format!("/api/notes/{id}");
    let (status, _, _) = w.call(Method::DELETE, &path, Some(&ana), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(w.list(&ana).await, Vec::<Value>::new());
    let (status, _, body) = w.call(Method::GET, &path, Some(&ana), None).await;
    assert_eq!(
        (status, body["slug"].as_str()),
        (StatusCode::NOT_FOUND, Some("note-not-found"))
    );
    assert_eq!(w.events_for(id), [NoteEvent::WRITTEN, NoteEvent::DELETED]);
}

// scenario: notes / El título es obligatorio
// scenario: notes / El título tiene como mucho 120 caracteres
// scenario: notes / El texto tiene como mucho 10.000 caracteres
#[tokio::test]
async fn invalid_notes_are_refused_with_a_slug_and_its_params() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    for (title, body, slug, params) in [
        (
            "   ".to_owned(),
            String::new(),
            "note-title-required",
            Value::Null,
        ),
        (
            "a".repeat(121),
            String::new(),
            "note-title-too-long",
            json!({ "max": 120 }),
        ),
        (
            "Bien".to_owned(),
            "a".repeat(10_001),
            "note-body-too-long",
            json!({ "max": 10_000 }),
        ),
    ] {
        let (status, location, error) = w
            .call(
                Method::POST,
                "/api/notes",
                Some(&ana),
                Some(json!({ "id": NoteId::generate(), "title": title, "body": body })),
            )
            .await;
        assert_eq!(
            (status, location),
            (StatusCode::BAD_REQUEST, None),
            "{slug}"
        );
        assert_eq!(error["slug"], slug);
        assert_eq!(error["params"], params);
        assert!(error["message"].is_string());
    }
    assert!(w.list(&ana).await.is_empty(), "nothing was saved");
}

// scenario: notes / Al editar una nota se aplican las mismas reglas
#[tokio::test]
async fn editing_follows_the_same_rules() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Correcta", "").await;
    let path = format!("/api/notes/{id}");
    for (title, body, slug) in [
        (String::new(), String::new(), "note-title-required"),
        ("a".repeat(121), String::new(), "note-title-too-long"),
        (
            "Correcta".to_owned(),
            "a".repeat(10_001),
            "note-body-too-long",
        ),
    ] {
        let (status, _, error) = w
            .call(
                Method::PUT,
                &path,
                Some(&ana),
                Some(json!({ "title": title, "body": body })),
            )
            .await;
        assert_eq!(
            (status, error["slug"].as_str()),
            (StatusCode::BAD_REQUEST, Some(slug))
        );
    }
    let (_, _, note) = w.call(Method::GET, &path, Some(&ana), None).await;
    assert_eq!(note["title"], "Correcta");
    assert_eq!(w.events_for(id), [NoteEvent::WRITTEN]);
}

// scenario: notes / La nota de otra persona no existe para mí
#[tokio::test]
async fn another_persons_note_is_404_for_every_operation() {
    let w = World::new();
    let (ana, bea) = (w.sign_in("member").await, w.sign_in("member").await);
    let id = w.write(&bea, "Privada", "Solo mía").await;
    let path = format!("/api/notes/{id}");
    for (method, body) in [
        (Method::GET, None),
        (Method::PUT, Some(json!({ "title": "Robada", "body": "" }))),
        (Method::DELETE, None),
    ] {
        let (status, _, error) = w.call(method.clone(), &path, Some(&ana), body).await;
        assert_eq!(
            (status, error["slug"].as_str()),
            (StatusCode::NOT_FOUND, Some("note-not-found")),
            "{method}"
        );
    }
    assert_eq!(w.list(&ana).await, Vec::<Value>::new());
    let (_, _, note) = w.call(Method::GET, &path, Some(&bea), None).await;
    assert_eq!(
        (note["title"].as_str(), note["body"].as_str()),
        (Some("Privada"), Some("Solo mía"))
    );
    assert_eq!(w.events_for(id), [NoteEvent::WRITTEN]);
}

// scenario: notes / Una persona administradora ve y cambia las notas de cualquiera
#[tokio::test]
async fn an_admin_sees_and_edits_anyones_notes() {
    let w = World::new();
    let (bea, admin) = (w.sign_in("member").await, w.sign_in("admin").await);
    let id = w.write(&bea, "Revisar", "").await;
    assert!(titles(&w.list(&admin).await).contains(&"Revisar"));
    let path = format!("/api/notes/{id}");
    assert_eq!(
        w.call(Method::GET, &path, Some(&admin), None).await.0,
        StatusCode::OK
    );
    let (status, _, _) = w
        .call(
            Method::PUT,
            &path,
            Some(&admin),
            Some(json!({ "title": "Revisada", "body": "ok" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, _, note) = w.call(Method::GET, &path, Some(&bea), None).await;
    assert_eq!(note["title"], "Revisada");
}

/// A role name this context does not know grants nothing.
#[tokio::test]
async fn an_unknown_role_is_a_plain_member() {
    let w = World::new();
    let (bea, stranger) = (w.sign_in("member").await, w.sign_in("superuser").await);
    let id = w.write(&bea, "Privada", "").await;
    let (status, _, _) = w
        .call(
            Method::GET,
            &format!("/api/notes/{id}"),
            Some(&stranger),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// scenario: notes / No puedo escribir dos notas con el mismo identificador
#[tokio::test]
async fn writing_the_same_id_twice_is_409() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Primera", "uno").await;
    let (status, _, error) = w
        .call(
            Method::POST,
            "/api/notes",
            Some(&ana),
            Some(json!({ "id": id, "title": "Segunda", "body": "dos" })),
        )
        .await;
    assert_eq!(
        (status, error["slug"].as_str()),
        (StatusCode::CONFLICT, Some("note-already-exists"))
    );
    let (_, _, note) = w
        .call(Method::GET, &format!("/api/notes/{id}"), Some(&ana), None)
        .await;
    assert_eq!(
        (note["title"].as_str(), note["body"].as_str()),
        (Some("Primera"), Some("uno"))
    );
}

// scenario: notes / Sin iniciar sesión no puedo ver ninguna nota
#[tokio::test]
async fn without_a_token_every_operation_is_401() {
    let w = World::new();
    let id = NoteId::generate();
    for (method, path) in [
        (Method::GET, "/api/notes".to_owned()),
        (Method::POST, "/api/notes".to_owned()),
        (Method::GET, format!("/api/notes/{id}")),
        (Method::PUT, format!("/api/notes/{id}")),
        (Method::DELETE, format!("/api/notes/{id}")),
    ] {
        for bearer in [None, Some("Bearer not-a-token")] {
            let (status, _, error) = w.call(method.clone(), &path, bearer, None).await;
            assert_eq!(
                (status, error["slug"].as_str()),
                (StatusCode::UNAUTHORIZED, Some("unauthenticated")),
                "{method} {path}"
            );
        }
    }
}

#[tokio::test]
async fn a_malformed_request_is_400_invalid_request() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let cases = [
        (
            Method::POST,
            "/api/notes".to_owned(),
            Some(json!({ "title": "sin id", "body": "" })),
        ),
        (
            Method::POST,
            "/api/notes".to_owned(),
            Some(json!({ "id": "nope", "title": "x", "body": "" })),
        ),
        (Method::POST, "/api/notes".to_owned(), None),
        // An id has one form: not another entity's, nor a bare UUID.
        (
            Method::POST,
            "/api/notes".to_owned(),
            Some(json!({ "id": FileId::generate(), "title": "x", "body": "" })),
        ),
        (Method::GET, "/api/notes/not-an-id".to_owned(), None),
        (Method::GET, "/api/notes?cursor=nope".to_owned(), None),
        (Method::GET, "/api/notes?cursor=".to_owned(), None),
        (
            Method::GET,
            format!("/api/notes?cursor={}", Uuid::now_v7()),
            None,
        ),
        (Method::GET, "/api/notes?limit=many".to_owned(), None),
        (
            Method::GET,
            format!("/api/notes/{}", FileId::generate()),
            None,
        ),
        (Method::GET, format!("/api/notes/{}", Uuid::now_v7()), None),
        (
            Method::PUT,
            format!("/api/notes/{}", NoteId::generate()),
            Some(json!({ "title": "x" })),
        ),
    ];
    for (method, path, body) in cases {
        let (status, _, error) = w.call(method.clone(), &path, Some(&ana), body).await;
        assert_eq!(
            (status, error["slug"].as_str()),
            (StatusCode::BAD_REQUEST, Some("invalid-request")),
            "{method} {path}"
        );
    }
}

#[tokio::test]
async fn the_request_id_becomes_the_events_correlation_id() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = NoteId::generate();
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/notes")
        .header(header::AUTHORIZATION, &ana)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-request-id", "req-42")
        .body(Body::from(
            json!({ "id": id, "title": "t", "body": "" }).to_string(),
        ))
        .unwrap();
    let res = w.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.headers()["x-request-id"], "req-42");
    let envelope = w.notes.outbox().pop().unwrap();
    assert_eq!(envelope.correlation_id.as_deref(), Some("req-42"));
}
