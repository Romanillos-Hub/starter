//! Component tests through the HTTP port: the real router nested under
//! `/api` the way the server does it, real tokens from the identity
//! context, the in-memory repository, a controllable clock. Each test that
//! covers a scenario of `features/notes.feature` says so.
use common::{auth::JwtAuthenticator, jsonapi::MEDIA_TYPE};
use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};

use adapter::{activity::ActivityMemoryRepository, organization::OrganizationMemoryRepository};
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
            organizations: Arc::<OrganizationMemoryRepository>::default(),
            organizations_read: Arc::<OrganizationMemoryRepository>::default(),
            activities: Arc::new(ActivityMemoryRepository::new(Arc::default())),
            activities_read: Arc::new(ActivityMemoryRepository::new(Arc::default())),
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
        let no_limit = common::rate_limit::RateLimit::new(0, None).unwrap();
        let app = Router::new().nest(
            "/api",
            router(application.clone(), Arc::new(auth), files, &no_limit),
        );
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
                .header(header::CONTENT_TYPE, MEDIA_TYPE)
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
        let content_type = res.headers().get(header::CONTENT_TYPE).cloned();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = if bytes.is_empty() {
            Value::Null
        } else {
            assert_eq!(content_type.unwrap(), MEDIA_TYPE);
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
                Some(note(id, &json!({ "title": title, "body": body }))),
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
        body["data"].as_array().unwrap().clone()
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
    notes
        .iter()
        .map(|n| n["attributes"]["title"].as_str().unwrap())
        .collect()
}

/// A request document about one note.
fn note(id: NoteId, attributes: &Value) -> Value {
    json!({ "data": { "type": "notes", "id": id, "attributes": attributes } })
}

/// The slug of the first error.
fn slug(body: &Value) -> Option<&str> {
    body["errors"][0]["code"].as_str()
}

// scenario: notes / Escribo una nota
#[tokio::test]
async fn writing_a_note_answers_201_with_the_note_and_its_location() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = NoteId::generate();
    let attributes = json!({ "title": "  Lista de la compra ", "body": "Pan y aceite" });
    let (status, location, written) = w
        .call(
            Method::POST,
            "/api/notes",
            Some(&ana),
            Some(note(id, &attributes)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let path = format!("/api/notes/{id}");
    assert_eq!(location.as_ref(), Some(&path));
    let (_, _, read) = w.call(Method::GET, &path, Some(&ana), None).await;
    assert_eq!(written, read, "the answer is what a read finds");
    let list = w.list(&ana).await;
    assert_eq!(
        titles(&list),
        ["Lista de la compra"],
        "the title is trimmed"
    );
    assert_eq!(list[0]["attributes"]["body"], "Pan y aceite");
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
            Method::PATCH,
            &format!("/api/notes/{monday}"),
            Some(&ana),
            Some(note(monday, &json!({ "body": "editada" }))),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(titles(&w.list(&ana).await), ["Lunes", "Martes"]);
}

// scenario: notes / Si tengo muchas notas, las veo por partes
#[tokio::test]
async fn the_link_of_a_page_leads_to_the_next_until_there_is_none() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    for n in 0..51 {
        // Several notes share each second.
        if n % 4 == 0 {
            w.tick();
        }
        w.write(&ana, &format!("Nota {n}"), "").await;
    }
    let get = async |path: &str| {
        let (status, _, page) = w.call(Method::GET, path, Some(&ana), None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        page
    };

    let first = get("/api/notes").await;
    assert_eq!(first["data"].as_array().unwrap().len(), 50, "the default");
    // The link is followed as it comes.
    let last = get(first["links"]["next"].as_str().unwrap()).await;
    assert_eq!(titles(last["data"].as_array().unwrap()), ["Nota 0"]);
    assert_eq!(last["links"], json!({ "next": null }), "present, and null");

    let two = get("/api/notes?page[size]=2").await;
    assert_eq!(two["data"].as_array().unwrap().len(), 2);
    let next = two["links"]["next"].as_str().unwrap();
    assert!(next.starts_with("/api/notes?page%5Bsize%5D=2&page%5Bafter%5D="));
    assert_eq!(get(next).await["data"].as_array().unwrap().len(), 2);
    let all = get("/api/notes?page%5Bsize%5D=100000").await;
    assert_eq!(all["data"].as_array().unwrap().len(), 51);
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
    let (_, _, me) = w.call(Method::GET, "/api/me", Some(&ana), None).await;
    assert_eq!(
        note,
        json!({ "data": {
            "type": "notes",
            "id": id,
            "attributes": {
                "title": "Ideas",
                "body": "Una por línea",
                "createdAt": "2027-01-15T08:00:00Z",
                "updatedAt": "2027-01-15T08:00:00Z",
            },
            "relationships": {
                "owner": { "data": { "type": "users", "id": me["data"]["id"] } },
            },
        } })
    );
}

// scenario: notes / Edito una de mis notas
#[tokio::test]
async fn editing_a_note_answers_it_changed() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Borrador", "").await;
    w.tick();
    let path = format!("/api/notes/{id}");
    let (status, _, edited) = w
        .call(
            Method::PATCH,
            &path,
            Some(&ana),
            Some(note(
                id,
                &json!({ "title": " Versión final ", "body": "Lista" }),
            )),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, read) = w.call(Method::GET, &path, Some(&ana), None).await;
    assert_eq!(edited, read, "the answer is what a read finds");
    let note = &read["data"]["attributes"];
    assert_eq!(
        (note["title"].as_str(), note["body"].as_str()),
        (Some("Versión final"), Some("Lista"))
    );
    assert!(note["updatedAt"].as_str() > note["createdAt"].as_str());
    assert_eq!(w.events_for(id), [NoteEvent::WRITTEN, NoteEvent::EDITED]);
}

#[tokio::test]
async fn editing_changes_only_what_is_sent() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Título", "Texto").await;
    let path = format!("/api/notes/{id}");
    let edit = async |attributes: Value| {
        w.tick();
        let (status, _, body) = w
            .call(
                Method::PATCH,
                &path,
                Some(&ana),
                Some(note(id, &attributes)),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        body["data"]["attributes"].clone()
    };
    let edited = edit(json!({ "body": "Otro texto" })).await;
    assert_eq!(
        (edited["title"].as_str(), edited["body"].as_str()),
        (Some("Título"), Some("Otro texto"))
    );
    // Nothing to change is not an edit.
    assert_eq!(edit(json!({})).await, edited);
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
        (status, slug(&body)),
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
    for (title, body, code, params) in [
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
                Some(note(
                    NoteId::generate(),
                    &json!({ "title": title, "body": body }),
                )),
            )
            .await;
        assert_eq!(
            (status, location),
            (StatusCode::BAD_REQUEST, None),
            "{code}"
        );
        let error = &error["errors"][0];
        assert_eq!(error["status"], "400");
        assert_eq!(error["code"], code);
        assert_eq!(error["meta"], params);
        assert!(error["title"].is_string());
        let at = if code.contains("title") {
            "title"
        } else {
            "body"
        };
        assert_eq!(error["source"]["pointer"], format!("/data/attributes/{at}"));
    }

    // Every mistake at once, so a form can show them all.
    let attributes = json!({ "title": "", "body": "a".repeat(10_001) });
    let (_, _, body) = w
        .call(
            Method::POST,
            "/api/notes",
            Some(&ana),
            Some(note(NoteId::generate(), &attributes)),
        )
        .await;
    let codes: Vec<_> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["note-title-required", "note-body-too-long"]);
    assert!(w.list(&ana).await.is_empty(), "nothing was saved");
}

// scenario: notes / Al editar una nota se aplican las mismas reglas
#[tokio::test]
async fn editing_follows_the_same_rules() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Correcta", "").await;
    let path = format!("/api/notes/{id}");
    for (title, body, code) in [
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
                Method::PATCH,
                &path,
                Some(&ana),
                Some(note(id, &json!({ "title": title, "body": body }))),
            )
            .await;
        assert_eq!(
            (status, slug(&error)),
            (StatusCode::BAD_REQUEST, Some(code))
        );
    }
    let (_, _, note) = w.call(Method::GET, &path, Some(&ana), None).await;
    assert_eq!(note["data"]["attributes"]["title"], "Correcta");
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
        (Method::PATCH, Some(note(id, &json!({ "title": "Robada" })))),
        (Method::DELETE, None),
    ] {
        let (status, _, error) = w.call(method.clone(), &path, Some(&ana), body).await;
        assert_eq!(
            (status, slug(&error)),
            (StatusCode::NOT_FOUND, Some("note-not-found")),
            "{method}"
        );
    }
    assert_eq!(w.list(&ana).await, Vec::<Value>::new());
    let (_, _, body) = w.call(Method::GET, &path, Some(&bea), None).await;
    let note = &body["data"]["attributes"];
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
            Method::PATCH,
            &path,
            Some(&admin),
            Some(note(id, &json!({ "title": "Revisada", "body": "ok" }))),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, note) = w.call(Method::GET, &path, Some(&bea), None).await;
    assert_eq!(note["data"]["attributes"]["title"], "Revisada");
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
            Some(note(id, &json!({ "title": "Segunda", "body": "dos" }))),
        )
        .await;
    assert_eq!(
        (status, slug(&error)),
        (StatusCode::CONFLICT, Some("note-already-exists"))
    );
    assert_eq!(error["errors"][0]["source"]["pointer"], "/data/id");
    let (_, _, body) = w
        .call(Method::GET, &format!("/api/notes/{id}"), Some(&ana), None)
        .await;
    let note = &body["data"]["attributes"];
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
        (Method::PATCH, format!("/api/notes/{id}")),
        (Method::DELETE, format!("/api/notes/{id}")),
    ] {
        for bearer in [None, Some("Bearer not-a-token")] {
            let (status, _, error) = w.call(method.clone(), &path, bearer, None).await;
            assert_eq!(
                (status, slug(&error)),
                (StatusCode::UNAUTHORIZED, Some("unauthenticated")),
                "{method} {path}"
            );
        }
    }
}

#[tokio::test]
async fn a_malformed_request_is_400_and_says_where() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let get = |path: String, source: Value| (Method::GET, path, None, source);
    let post = |body: Value, pointer: &str| {
        let path = "/api/notes".to_owned();
        (
            Method::POST,
            path,
            Some(body),
            json!({ "pointer": pointer }),
        )
    };
    let data = |id: Value, attributes: Value| json!({ "data": { "type": "notes", "id": id, "attributes": attributes } });
    let full = json!({ "title": "x", "body": "" });
    let written = w.write(&ana, "Una", "").await;
    let cases = [
        post(
            json!({ "data": { "type": "notes", "attributes": full } }),
            "/data",
        ),
        post(data(json!("nope"), full.clone()), "/data/id"),
        // An id has one form: not another entity's, nor a bare UUID.
        post(data(json!(FileId::generate()), full), "/data/id"),
        post(
            data(json!(NoteId::generate()), json!({ "title": "x" })),
            "/data/attributes",
        ),
        post(json!({ "title": "x" }), ""),
        get("/api/notes/not-an-id".to_owned(), Value::Null),
        get(format!("/api/notes/{}", FileId::generate()), Value::Null),
        get(format!("/api/notes/{}", Uuid::now_v7()), Value::Null),
        get(
            "/api/notes?page[after]=nope".to_owned(),
            json!({ "parameter": "page[after]" }),
        ),
        get(
            "/api/notes?page[after]=".to_owned(),
            json!({ "parameter": "page[after]" }),
        ),
        get(
            format!("/api/notes?page[after]={}", Uuid::now_v7()),
            json!({ "parameter": "page[after]" }),
        ),
        get(
            "/api/notes?page[size]=many".to_owned(),
            json!({ "parameter": "page[size]" }),
        ),
        // Not built is said, not ignored.
        get(
            "/api/notes?include=owner".to_owned(),
            json!({ "parameter": "include" }),
        ),
        get(
            format!("/api/notes/{written}?fields[notes]=title"),
            json!({ "parameter": "fields[notes]" }),
        ),
    ];
    for (method, path, body, source) in cases {
        let (status, _, error) = w.call(method.clone(), &path, Some(&ana), body).await;
        assert_eq!(
            (status, slug(&error)),
            (StatusCode::BAD_REQUEST, Some("invalid-request")),
            "{method} {path}"
        );
        assert_eq!(error["errors"][0]["source"], source, "{method} {path}");
    }
}

#[tokio::test]
async fn an_edit_is_about_the_note_of_its_address_and_what_a_person_may_change() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.write(&ana, "Una", "").await;
    let data = |kind: &str, id: NoteId, rest: Value| {
        let mut data = json!({ "type": kind, "id": id });
        data.as_object_mut()
            .unwrap()
            .extend(rest.as_object().unwrap().clone());
        json!({ "data": data })
    };
    let owner = json!({ "owner": { "data": { "type": "users", "id": UserId::generate() } } });
    for (body, status, code, pointer) in [
        (
            data("files", id, json!({})),
            409,
            "resource-mismatch",
            "/data/type",
        ),
        (
            data("notes", NoteId::generate(), json!({})),
            409,
            "resource-mismatch",
            "/data/id",
        ),
        (
            data(
                "notes",
                id,
                json!({ "attributes": { "createdAt": "2020-01-01T00:00:00Z" } }),
            ),
            403,
            "read-only-member",
            "/data/attributes/createdAt",
        ),
        (
            data("notes", id, json!({ "relationships": owner })),
            403,
            "read-only-member",
            "/data/relationships/owner",
        ),
        (
            data("notes", id, json!({ "attributes": { "title": null } })),
            400,
            "invalid-request",
            "/data/attributes/title",
        ),
    ] {
        let (answered, _, error) = w
            .call(
                Method::PATCH,
                &format!("/api/notes/{id}"),
                Some(&ana),
                Some(body),
            )
            .await;
        assert_eq!((answered.as_u16(), slug(&error)), (status, Some(code)));
        assert_eq!(error["errors"][0]["source"]["pointer"], pointer);
    }
    assert_eq!(w.events_for(id), [NoteEvent::WRITTEN]);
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
        .header(header::CONTENT_TYPE, MEDIA_TYPE)
        .header("x-request-id", "req-42")
        .body(Body::from(
            note(id, &json!({ "title": "t", "body": "" })).to_string(),
        ))
        .unwrap();
    let res = w.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.headers()["x-request-id"], "req-42");
    let envelope = w.notes.outbox().pop().unwrap();
    assert_eq!(envelope.correlation_id.as_deref(), Some("req-42"));
}
