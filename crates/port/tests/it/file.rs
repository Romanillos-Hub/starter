//! Component tests through the HTTP port: the real router nested under
//! `/api` the way the server does it, real tokens from the identity
//! context, the in-memory repository, real storage (memory by default; a
//! local folder, and S3 when `TEST_S3_BUCKET` is set, for the round trip),
//! a controllable clock for links. Each test that covers a scenario of
//! `features/files.feature` says so.
use common::{auth::JwtAuthenticator, jsonapi::MEDIA_TYPE};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use adapter::{activity::ActivityMemoryRepository, organization::OrganizationMemoryRepository};
use adapter::{
    file::FileMemoryRepository,
    note::NoteMemoryRepository,
    storage::{S3Config, StorageLocal, StorageMemory, StorageS3},
};
use adapter::{
    identity::IdentityMemoryStore, password_hasher_argon2::PasswordHasherArgon2,
    random_bytes_os::RandomBytesOs, token_signer_ed25519::TokenSignerEd25519,
};
use app::{
    Application, IdentityOutputs, Outputs, blob_key,
    command::{CreateUser, PasswordGrant, RemoveBlobHandler},
    storage::{FileStorage, StorageError},
    token_issuer::TokenConfig,
};
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use common::clock::SystemClock;
use common::{
    file::{DEFAULT_MAX_UPLOAD_BYTES, LinkSigner, OCTET_STREAM, TEXT_PLAIN},
    messaging::EventHandler,
};
use domain::file::{BlobId, FileEvent, FileId};
use domain::{
    UserId,
    identity::{Email, Locale, PlainPassword, RoleName},
};
use http_body_util::BodyExt;
use port::{
    event::RemoveUnusedContent,
    http::{file::FileHttpConfig, router},
};
use serde_json::Value;
use tower::ServiceExt;
use uuid::Uuid;

const ISSUER: &str = "http://starter.test";
const AUDIENCE: &str = "starter";
const PASSWORD: &str = "correct horse battery staple";

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n";

struct World {
    app: Router,
    files: Arc<FileMemoryRepository>,
    application: Arc<Application>,
    storage: Arc<dyn FileStorage>,
    /// Unix seconds as the link signer sees them.
    now: Arc<AtomicU64>,
    _dirs: Vec<tempfile::TempDir>,
}

impl World {
    fn new() -> Self {
        Self::with_storage(Arc::new(StorageMemory::new()), Vec::new())
    }

    fn local() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let storage = Arc::new(StorageLocal::new(&dir.path().join("files")).unwrap());
        Self::with_storage(storage, vec![dir])
    }

    fn s3() -> Option<Self> {
        let config =
            S3Config::from_lookup(|name| std::env::var(format!("TEST_{name}")).ok()).unwrap();
        let Some(config) = config else {
            eprintln!("TEST_S3_BUCKET not set: skipping the S3 round trip");
            return None;
        };
        Some(Self::with_storage(
            Arc::new(StorageS3::new(&config).unwrap()),
            Vec::new(),
        ))
    }

    fn with_storage(storage: Arc<dyn FileStorage>, mut dirs: Vec<tempfile::TempDir>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let signer =
            TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), ISSUER, AUDIENCE)
                .unwrap();
        let auth =
            JwtAuthenticator::new(signer.public_key_pem().as_bytes(), ISSUER, AUDIENCE).unwrap();
        let store = Arc::new(IdentityMemoryStore::default());
        let files = Arc::new(FileMemoryRepository::default());
        let application = Arc::new(Application::new(Outputs {
            notes: Arc::new(NoteMemoryRepository::default()),
            note_read: Arc::new(NoteMemoryRepository::default()),
            files: files.clone(),
            file_read: files.clone(),
            organizations: Arc::<OrganizationMemoryRepository>::default(),
            organizations_read: Arc::<OrganizationMemoryRepository>::default(),
            activities: Arc::new(ActivityMemoryRepository::new(Arc::default())),
            activities_read: Arc::new(ActivityMemoryRepository::new(Arc::default())),
            storage: storage.clone(),
            clock: Arc::new(SystemClock),
            identity: IdentityOutputs {
                users: store.clone(),
                refresh: store,
                hasher: Arc::new(PasswordHasherArgon2),
                signer: Arc::new(signer),
                random: Arc::new(RandomBytesOs),
                tokens: TokenConfig::default(),
            },
        }));
        let now = Arc::new(AtomicU64::new(1_800_000_000));
        let clock = now.clone();
        let config = FileHttpConfig::new(
            LinkSigner::derive(b"test signing key", "files"),
            DEFAULT_MAX_UPLOAD_BYTES,
        )
        .with_clock(move || clock.load(Ordering::SeqCst));
        let no_limit = common::rate_limit::RateLimit::new(0, None).unwrap();
        let app = Router::new().nest(
            "/api",
            router(application.clone(), Arc::new(auth), config, &no_limit),
        );
        dirs.push(dir);
        Self {
            app,
            files,
            application,
            storage,
            now,
            _dirs: dirs,
        }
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

    async fn send(&self, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, headers, body)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        bearer: Option<&str>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(bearer) = bearer {
            req = req.header(header::AUTHORIZATION, bearer);
        }
        let (status, headers, body) = self.send(req.body(Body::empty()).unwrap()).await;
        (status, headers, json(&body))
    }

    /// POST /api/files (with `id`) or PUT /api/files/{id}/content.
    async fn send_file(
        &self,
        method: Method,
        path: &str,
        bearer: &str,
        id: Option<FileId>,
        file_name: &str,
        bytes: &[u8],
    ) -> (StatusCode, HeaderMap, Value) {
        let boundary = "starter-test-boundary";
        let mut body = Vec::new();
        if let Some(id) = id {
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"id\"\r\n\r\n{id}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
                 filename=\"{file_name}\"\r\nContent-Type: image/png\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, bearer)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))
            .unwrap();
        let (status, headers, body) = self.send(req).await;
        (status, headers, json(&body))
    }

    /// Upload a file and return its id.
    async fn upload(&self, bearer: &str, file_name: &str, bytes: &[u8]) -> FileId {
        let id = FileId::generate();
        let (status, _, body) = self
            .send_file(
                Method::POST,
                "/api/files",
                bearer,
                Some(id),
                file_name,
                bytes,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        id
    }

    async fn replace(&self, bearer: &str, id: FileId, file_name: &str, bytes: &[u8]) -> StatusCode {
        let path = format!("/api/files/{id}/content");
        let (status, _, _) = self
            .send_file(Method::PUT, &path, bearer, None, file_name, bytes)
            .await;
        status
    }

    async fn list(&self, bearer: &str) -> Vec<Value> {
        let (status, _, body) = self.call(Method::GET, "/api/files", Some(bearer)).await;
        assert_eq!(status, StatusCode::OK);
        body["data"].as_array().unwrap().clone()
    }

    async fn links(&self, bearer: &str, id: FileId) -> Value {
        let (status, headers, body) = self
            .call(Method::GET, &format!("/api/files/{id}/links"), Some(bearer))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
        assert_eq!(body["data"]["type"], "file-links");
        assert_eq!(body["data"]["id"], id.to_string());
        body["data"]["attributes"].clone()
    }

    /// Follow a signed link the way a browser does: no bearer token.
    async fn open(&self, link: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        self.send(Request::get(link).body(Body::empty()).unwrap())
            .await
    }

    async fn download(&self, bearer: &str, id: FileId) -> (StatusCode, HeaderMap, Vec<u8>) {
        let links = self.links(bearer, id).await;
        self.open(links["download"].as_str().unwrap()).await
    }

    fn events_for(&self, id: FileId) -> Vec<String> {
        self.files
            .outbox()
            .into_iter()
            .filter(|e| e.payload["file_id"] == id.to_string().as_str())
            .map(|e| e.name)
            .collect()
    }

    /// The stored objects this file has had, in upload order.
    fn blobs_of(&self, id: FileId) -> Vec<BlobId> {
        self.files
            .outbox()
            .into_iter()
            .filter(|e| e.payload["file_id"] == id.to_string().as_str())
            .filter(|e| e.name != FileEvent::DELETED)
            .map(|e| e.payload["blob_id"].as_str().unwrap().parse().unwrap())
            .collect()
    }

    async fn stored(&self, id: FileId, blob: BlobId) -> Result<Vec<u8>, StorageError> {
        let key = blob_key(id, blob).unwrap();
        self.storage.get(&key).await.map(|b| b.to_vec())
    }

    /// What the outbox dispatcher does in the server: hand every event to
    /// the event port (twice: delivery is at-least-once).
    async fn deliver_events(&self) {
        let handler =
            RemoveUnusedContent::new(Arc::new(RemoveBlobHandler::new(self.storage.clone())));
        for envelope in self.files.outbox() {
            if handler.events().contains(&envelope.name.as_str()) {
                handler.handle(&envelope).await.unwrap();
                handler.handle(&envelope).await.unwrap();
            }
        }
    }
}

fn json(bytes: &[u8]) -> Value {
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(bytes).unwrap_or(Value::Null)
    }
}

fn names(files: &[Value]) -> Vec<&str> {
    files
        .iter()
        .map(|f| f["attributes"]["name"].as_str().unwrap())
        .collect()
}

/// The slug of the first error.
fn slug(body: &Value) -> Option<&str> {
    body["errors"][0]["code"].as_str()
}

fn disposition(headers: &HeaderMap) -> &str {
    headers[header::CONTENT_DISPOSITION].to_str().unwrap()
}

// scenario: files / Subo un archivo
#[tokio::test]
async fn uploading_a_file_answers_201_and_lists_it_with_name_type_and_size() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = FileId::generate();
    let (status, headers, uploaded) = w
        .send_file(Method::POST, "/api/files", &ana, Some(id), "acta.pdf", PDF)
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let path = format!("/api/files/{id}");
    assert_eq!(headers[header::LOCATION], path);
    assert_eq!(headers[header::CONTENT_TYPE], MEDIA_TYPE);
    let (_, _, read) = w.call(Method::GET, &path, Some(&ana)).await;
    assert_eq!(uploaded, read, "the answer is what a read finds");

    let list = w.list(&ana).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], id.to_string());
    let file = &list[0]["attributes"];
    assert_eq!(file["name"], "acta.pdf");
    assert_eq!(file["contentType"], "application/pdf");
    assert_eq!(file["size"], PDF.len());
    assert_eq!(file["previewable"], true);
    assert_eq!(w.events_for(id), vec![FileEvent::UPLOADED]);
}

#[tokio::test]
async fn uploading_twice_with_one_id_is_refused_and_stores_nothing_more() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.upload(&ana, "uno.txt", b"uno").await;
    let (status, _, body) = w
        .send_file(
            Method::POST,
            "/api/files",
            &ana,
            Some(id),
            "dos.txt",
            b"dos",
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(slug(&body), Some("file-already-exists"));
    // The refused upload's bytes were removed again; the first file is intact.
    let (_, _, bytes) = w.download(&ana, id).await;
    assert_eq!(bytes, b"uno");
    assert_eq!(w.blobs_of(id).len(), 1);
}

// scenario: files / Veo mis archivos, el último que he cambiado primero
#[tokio::test]
async fn the_list_shows_own_files_most_recently_changed_first() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let bea = w.sign_in("member").await;
    let monday = w.upload(&ana, "lunes.txt", b"1").await;
    w.upload(&ana, "martes.txt", b"2").await;
    w.upload(&bea, "de bea.txt", b"3").await;
    // The system clock moves on between uploads; make sure it has.
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    assert_eq!(
        w.replace(&ana, monday, "lunes.txt", b"1b").await,
        StatusCode::OK
    );

    assert_eq!(names(&w.list(&ana).await), vec!["lunes.txt", "martes.txt"]);
}

#[tokio::test]
async fn the_list_is_read_a_page_at_a_time() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    for name in ["uno.txt", "dos.txt", "tres.txt"] {
        w.upload(&ana, name, b"x").await;
    }
    let get = async |path: &str| {
        let (status, _, page) = w.call(Method::GET, path, Some(&ana)).await;
        (status, page)
    };
    let (_, first) = get("/api/files?page[size]=2").await;
    let (_, last) = get(first["links"]["next"].as_str().unwrap()).await;
    assert!(last["links"]["next"].is_null());
    let names: Vec<&str> = [&first, &last]
        .into_iter()
        .flat_map(|page| names(page["data"].as_array().unwrap()))
        .collect();
    assert_eq!(names, ["tres.txt", "dos.txt", "uno.txt"]);

    let (status, error) = get("/api/files?page[after]=nope").await;
    assert_eq!(
        (status, slug(&error)),
        (StatusCode::BAD_REQUEST, Some("invalid-request"))
    );
}

// scenario: files / Veo los detalles de uno de mis archivos
#[tokio::test]
async fn the_details_say_name_type_size_and_when() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.upload(&ana, "foto.png", PNG).await;
    let (status, _, body) = w
        .call(Method::GET, &format!("/api/files/{id}"), Some(&ana))
        .await;
    assert_eq!(status, StatusCode::OK);
    let file = &body["data"]["attributes"];
    assert_eq!(file["name"], "foto.png");
    assert_eq!(file["contentType"], "image/png");
    assert_eq!(file["size"], PNG.len());
    assert!(file["uploadedAt"].is_string());
    assert_eq!(file["uploadedAt"], file["updatedAt"]);
    assert!(file.get("blobId").is_none(), "storage details stay inside");
}

// scenario: files / Veo una imagen, un PDF o un texto sin descargarlo
#[tokio::test]
async fn images_pdfs_and_text_get_a_view_link_that_shows_them_inline() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    for (name, bytes, content_type) in [
        ("foto.png", PNG, "image/png"),
        ("acta.pdf", PDF, "application/pdf"),
        ("notas.txt", "Hola, ¿qué tal?".as_bytes(), TEXT_PLAIN),
    ] {
        let id = w.upload(&ana, name, bytes).await;
        let links = w.links(&ana, id).await;
        // Five minutes from "now".
        let expires = time::OffsetDateTime::parse(
            links["expiresAt"].as_str().unwrap(),
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap();
        assert_eq!(expires.unix_timestamp(), 1_800_000_000 + 300);

        let view = links["view"].as_str().unwrap();
        assert!(
            view.starts_with(&format!("/api/files/{id}/content/")),
            "{view}"
        );
        let (status, headers, body) = w.open(view).await;
        assert_eq!(status, StatusCode::OK, "{name}");
        assert_eq!(body, bytes);
        assert_eq!(headers[header::CONTENT_TYPE], content_type);
        assert!(disposition(&headers).starts_with("inline;"), "{name}");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
    }
}

// scenario: files / Descargo uno de mis archivos
#[tokio::test]
async fn downloading_gives_the_same_bytes_with_the_original_name() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.upload(&ana, "presupuesto 2026.pdf", PDF).await;
    let (status, headers, body) = w.download(&ana, id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, PDF);
    assert_eq!(
        disposition(&headers),
        "attachment; filename=\"presupuesto 2026.pdf\"; filename*=UTF-8''presupuesto%202026.pdf"
    );
}

async fn replacing_switches_the_content_and_removes_the_old_bytes(w: World) {
    let ana = w.sign_in("member").await;
    let id = w.upload(&ana, "borrador.txt", b"primera version").await;
    assert_eq!(w.replace(&ana, id, "final.pdf", PDF).await, StatusCode::OK);

    let (_, _, body) = w
        .call(Method::GET, &format!("/api/files/{id}"), Some(&ana))
        .await;
    let file = &body["data"]["attributes"];
    assert_eq!(file["name"], "final.pdf");
    assert_eq!(file["contentType"], "application/pdf");
    assert_eq!(file["size"], PDF.len());
    let (_, _, bytes) = w.download(&ana, id).await;
    assert_eq!(bytes, PDF);
    assert_eq!(
        w.events_for(id),
        vec![FileEvent::UPLOADED, FileEvent::REPLACED]
    );

    let [old, new] = w.blobs_of(id)[..] else {
        panic!("two stored objects")
    };
    assert_eq!(w.stored(id, old).await.unwrap(), b"primera version");
    w.deliver_events().await;
    assert!(matches!(
        w.stored(id, old).await,
        Err(StorageError::NotFound)
    ));
    assert_eq!(w.stored(id, new).await.unwrap(), PDF);
}

// scenario: files / Sustituyo uno de mis archivos por otro
#[tokio::test]
async fn replacing_on_memory_storage() {
    replacing_switches_the_content_and_removes_the_old_bytes(World::new()).await;
}

#[tokio::test]
async fn replacing_on_a_local_folder() {
    replacing_switches_the_content_and_removes_the_old_bytes(World::local()).await;
}

#[tokio::test]
async fn replacing_on_s3() {
    if let Some(w) = World::s3() {
        replacing_switches_the_content_and_removes_the_old_bytes(w).await;
    }
}

// scenario: files / Borro uno de mis archivos
#[tokio::test]
async fn deleting_removes_the_record_now_and_the_bytes_after_the_event() {
    let w = World::local();
    let ana = w.sign_in("member").await;
    let id = w.upload(&ana, "para tirar.txt", b"adios").await;
    let link = w.links(&ana, id).await["download"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _, _) = w
        .call(Method::DELETE, &format!("/api/files/{id}"), Some(&ana))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    assert_eq!(names(&w.list(&ana).await), Vec::<&str>::new());
    let (status, _, body) = w
        .call(Method::GET, &format!("/api/files/{id}"), Some(&ana))
        .await;
    assert_eq!(
        (status, slug(&body)),
        (StatusCode::NOT_FOUND, Some("file-not-found"))
    );
    // A link signed before the delete serves nothing now.
    let (status, _, _) = w.open(&link).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        w.events_for(id),
        vec![FileEvent::UPLOADED, FileEvent::DELETED]
    );

    let [blob] = w.blobs_of(id)[..] else {
        panic!("one stored object")
    };
    assert!(
        w.stored(id, blob).await.is_ok(),
        "the bytes go with the event"
    );
    w.deliver_events().await;
    assert!(matches!(
        w.stored(id, blob).await,
        Err(StorageError::NotFound)
    ));
}

// scenario: files / El tipo lo decide el contenido, no el nombre
#[tokio::test]
async fn the_type_comes_from_the_bytes_and_unsafe_types_are_only_downloaded() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let text = w.upload(&ana, "foto.png", b"esto es texto").await;
    let (_, _, body) = w
        .call(Method::GET, &format!("/api/files/{text}"), Some(&ana))
        .await;
    let file = &body["data"]["attributes"];
    assert_eq!(file["contentType"], TEXT_PLAIN);

    for (name, bytes) in [
        (
            "pagina.html",
            &b"<!doctype html><script>alert(1)</script>"[..],
        ),
        (
            "dibujo.svg",
            &b"<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>"[..],
        ),
    ] {
        let id = w.upload(&ana, name, bytes).await;
        let (_, _, body) = w
            .call(Method::GET, &format!("/api/files/{id}"), Some(&ana))
            .await;
        let file = &body["data"]["attributes"];
        assert_eq!(file["contentType"], OCTET_STREAM, "{name}");
        assert_eq!(file["previewable"], false, "{name}");
        let links = w.links(&ana, id).await;
        assert!(links.get("view").is_none(), "{name}");
        let (status, headers, _) = w.open(links["download"].as_str().unwrap()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], OCTET_STREAM);
        assert!(disposition(&headers).starts_with("attachment;"));
        assert!(
            headers[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("sandbox")
        );
    }
}

// scenario: files / Un archivo ocupa como mucho 10 MB
#[tokio::test]
async fn a_file_over_10_mb_is_refused_with_the_limit() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let big = vec![b'a'; DEFAULT_MAX_UPLOAD_BYTES + 1];
    let (status, _, body) = w
        .send_file(
            Method::POST,
            "/api/files",
            &ana,
            Some(FileId::generate()),
            "big.txt",
            &big,
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(slug(&body), Some("file-too-large"));
    assert_eq!(body["errors"][0]["meta"]["max"], 10_485_760);
    assert_eq!(body["errors"][0]["meta"]["maxMb"], 10);
    assert_eq!(names(&w.list(&ana).await), Vec::<&str>::new());

    // Exactly the limit is fine.
    let ok = vec![b'a'; DEFAULT_MAX_UPLOAD_BYTES];
    w.upload(&ana, "justo.txt", &ok).await;
}

// scenario: files / Un archivo vacío no se sube
#[tokio::test]
async fn an_empty_file_or_a_form_without_one_is_refused() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let (status, _, body) = w
        .send_file(
            Method::POST,
            "/api/files",
            &ana,
            Some(FileId::generate()),
            "vacio.txt",
            b"",
        )
        .await;
    assert_eq!(
        (status, slug(&body)),
        (StatusCode::BAD_REQUEST, Some("file-empty"))
    );

    // No id, or no file part at all.
    let (status, _, body) = w
        .send_file(Method::POST, "/api/files", &ana, None, "a.txt", b"a")
        .await;
    assert_eq!(
        (status, slug(&body)),
        (StatusCode::BAD_REQUEST, Some("invalid-request"))
    );
    let (status, _, body) = w.call(Method::POST, "/api/files", Some(&ana)).await;
    assert_eq!(
        (status, slug(&body)),
        (StatusCode::BAD_REQUEST, Some("invalid-request"))
    );
    assert_eq!(names(&w.list(&ana).await), Vec::<&str>::new());
}

// scenario: files / Un enlace para ver o descargar sirve para un solo archivo y caduca
#[tokio::test]
async fn a_link_works_for_one_file_unchanged_and_until_it_expires() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let id = w.upload(&ana, "a.txt", b"a").await;
    let other = w.upload(&ana, "b.txt", b"b").await;
    let link = w.links(&ana, id).await["download"]
        .as_str()
        .unwrap()
        .to_owned();
    let token = link.rsplit('/').next().unwrap();

    // For another file.
    let (status, _, _) = w.open(&format!("/api/files/{other}/content/{token}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Modified: one character of the signature, or the claims.
    let mut forged = link.clone();
    let last = forged.pop().unwrap();
    forged.push(if last == 'A' { 'B' } else { 'A' });
    let (status, _, _) = w.open(&forged).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = w.open(&format!("/api/files/{id}/content/garbage")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Still fine just before it expires, refused from the second it does.
    w.now.fetch_add(299, Ordering::SeqCst);
    assert_eq!(w.open(&link).await.0, StatusCode::OK);
    w.now.fetch_add(1, Ordering::SeqCst);
    let (status, headers, body) = w.open(&link).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(slug(&json(&body)), Some("file-link-expired"));
    assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
}

// scenario: files / El archivo de otra persona no existe para mí
#[tokio::test]
async fn another_persons_file_does_not_exist_for_me() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let bea = w.sign_in("member").await;
    let id = w.upload(&ana, "privado.txt", b"secreto").await;

    for (method, path) in [
        (Method::GET, format!("/api/files/{id}")),
        (Method::GET, format!("/api/files/{id}/links")),
        (Method::DELETE, format!("/api/files/{id}")),
    ] {
        let (status, _, body) = w.call(method.clone(), &path, Some(&bea)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
        assert_eq!(slug(&body), Some("file-not-found"));
    }
    assert_eq!(
        w.replace(&bea, id, "mio.txt", b"mio").await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(names(&w.list(&bea).await), Vec::<&str>::new());

    let (_, _, body) = w
        .call(Method::GET, &format!("/api/files/{id}"), Some(&ana))
        .await;
    let file = &body["data"]["attributes"];
    assert_eq!(file["name"], "privado.txt");
    let (_, _, bytes) = w.download(&ana, id).await;
    assert_eq!(bytes, b"secreto");
    assert_eq!(
        w.blobs_of(id).len(),
        1,
        "the refused replace stored nothing"
    );
}

// scenario: files / Una persona administradora ve y cambia los archivos de cualquiera
#[tokio::test]
async fn an_admin_sees_downloads_and_replaces_anyones_file() {
    let w = World::new();
    let ana = w.sign_in("member").await;
    let admin = w.sign_in("admin").await;
    let id = w.upload(&ana, "revisar.txt", b"v1").await;
    assert!(names(&w.list(&admin).await).contains(&"revisar.txt"));
    let (_, _, bytes) = w.download(&admin, id).await;
    assert_eq!(bytes, b"v1");
    assert_eq!(
        w.replace(&admin, id, "revisado.txt", b"v2").await,
        StatusCode::OK
    );
    let (_, _, bytes) = w.download(&ana, id).await;
    assert_eq!(bytes, b"v2");
}

// scenario: files / Sin iniciar sesión no puedo ver ningún archivo
#[tokio::test]
async fn without_a_token_nothing_is_answered() {
    let w = World::new();
    let id = FileId::generate();
    for (method, path) in [
        (Method::GET, "/api/files".to_owned()),
        (Method::POST, "/api/files".to_owned()),
        (Method::GET, format!("/api/files/{id}")),
        (Method::GET, format!("/api/files/{id}/links")),
        (Method::PUT, format!("/api/files/{id}/content")),
        (Method::DELETE, format!("/api/files/{id}")),
    ] {
        let (status, _, body) = w.call(method.clone(), &path, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(slug(&body), Some("unauthenticated"));
    }
}
