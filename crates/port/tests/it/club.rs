//! The world of the organization, membership, activity and sign-up tests:
//! the real router under `/api`, people with real tokens, the in-memory
//! adapters, a controllable clock, and the events delivered when asked.
use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};

use adapter::{
    activity::ActivityMemoryRepository, file::FileMemoryRepository, identity::IdentityMemoryStore,
    note::NoteMemoryRepository, organization::OrganizationMemoryRepository,
    password_hasher_argon2::PasswordHasherArgon2, random_bytes_os::RandomBytesOs,
    storage::StorageMemory, token_signer_ed25519::TokenSignerEd25519,
};
use app::{
    Application, Clock, IdentityOutputs, Outputs,
    command::{CreateUser, PasswordGrant, ReleaseMemberHandler},
    token_issuer::TokenConfig,
};
use axum::{
    Router,
    body::Body,
    http::{Method, Request, header},
};
use common::{
    auth::JwtAuthenticator,
    file::{DEFAULT_MAX_UPLOAD_BYTES, LinkSigner},
    jsonapi::MEDIA_TYPE,
    messaging::EventHandler,
};
use domain::{
    UserId,
    activity::{ActivityId, SignUpId},
    identity::{Email, Locale, PlainPassword, RoleName},
    organization::{MembershipId, OrganizationId},
};
use http_body_util::BodyExt;
use port::{
    event::ReleaseFormerMember,
    http::{file::FileHttpConfig, router},
};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;
use uuid::Uuid;

const ISSUER: &str = "http://starter.test";
const AUDIENCE: &str = "starter";
const PASSWORD: &str = "correct horse battery staple";

struct TestClock(AtomicI64);

impl Clock for TestClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(self.0.load(Ordering::SeqCst)).unwrap()
    }
}

pub struct Person {
    pub email: String,
    bearer: String,
}

/// Status and body: what almost every assertion looks at.
pub struct Answer {
    pub status: u16,
    pub location: Option<String>,
    pub body: Value,
}

impl Answer {
    /// Status, slug and where it points: a refusal, whole.
    pub fn refusal(&self) -> (u16, &str, &str) {
        let error = &self.body["errors"][0];
        let source = &error["source"];
        let at = source["pointer"].as_str().or(source["parameter"].as_str());
        (
            self.status,
            error["code"].as_str().unwrap_or("no error"),
            at.unwrap_or(""),
        )
    }

    pub fn ok(self) -> Value {
        assert!((200..300).contains(&self.status), "{}", self.body);
        self.body
    }
}

pub struct Club {
    router: Router,
    application: Arc<Application>,
    organizations: Arc<OrganizationMemoryRepository>,
    activities: Arc<ActivityMemoryRepository>,
    clock: Arc<TestClock>,
    _dir: tempfile::TempDir,
}

impl Club {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let signer =
            TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), ISSUER, AUDIENCE)
                .unwrap();
        let auth =
            JwtAuthenticator::new(signer.public_key_pem().as_bytes(), ISSUER, AUDIENCE).unwrap();
        let store = Arc::new(IdentityMemoryStore::default());
        let organizations = Arc::new(OrganizationMemoryRepository::default());
        let activities = Arc::new(ActivityMemoryRepository::new(organizations.clone()));
        let clock = Arc::new(TestClock(AtomicI64::new(1_800_000_000)));
        let application = Arc::new(Application::new(Outputs {
            notes: Arc::new(NoteMemoryRepository::default()),
            note_read: Arc::new(NoteMemoryRepository::default()),
            files: Arc::new(FileMemoryRepository::default()),
            file_read: Arc::new(FileMemoryRepository::default()),
            organizations: organizations.clone(),
            organizations_read: organizations.clone(),
            activities: activities.clone(),
            activities_read: activities.clone(),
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
        let api = router(application.clone(), Arc::new(auth), files, &no_limit);
        Self {
            router: Router::new().nest("/api", api),
            application,
            organizations,
            activities,
            clock,
            _dir: dir,
        }
    }

    pub fn tick(&self) {
        self.clock.0.fetch_add(1, Ordering::SeqCst);
    }

    /// `hours` from now, as a client writes it.
    pub fn in_hours(&self, hours: i64) -> String {
        let at = self.clock.now() + Duration::hours(hours);
        at.format(&Rfc3339).unwrap()
    }

    /// Someone with an account, signed in.
    pub async fn person(&self, role: &str) -> Person {
        let email = format!("{}@starter.test", Uuid::now_v7().simple());
        let command = &self.application.command;
        let account = CreateUser {
            id: UserId::generate(),
            email: Email::parse(&email).unwrap(),
            locale: Locale::parse("es").unwrap(),
            password: PlainPassword::parse(PASSWORD.into()).unwrap(),
            roles: vec![RoleName::parse(role).unwrap()],
        };
        command.create_user.handle(account).await.unwrap();
        let grant = PasswordGrant {
            username: email.clone(),
            password: PASSWORD.into(),
        };
        let pair = command.password_grant.handle(grant).await.unwrap();
        let bearer = format!("Bearer {}", pair.access_token);
        Person { email, bearer }
    }

    async fn call(&self, by: &Person, method: Method, path: &str, body: Option<Value>) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api{path}"))
            .header(header::AUTHORIZATION, &by.bearer);
        let request = match body {
            Some(json) => request
                .header(header::CONTENT_TYPE, MEDIA_TYPE)
                .body(Body::from(json.to_string())),
            None => request.body(Body::empty()),
        };
        let response = self.router.clone().oneshot(request.unwrap()).await.unwrap();
        let location = response.headers().get(header::LOCATION);
        let location = location.map(|v| v.to_str().unwrap().to_owned());
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Answer {
            status,
            location,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    pub async fn get(&self, by: &Person, path: &str) -> Answer {
        self.call(by, Method::GET, path, None).await
    }

    pub async fn post(&self, by: &Person, path: &str, body: Value) -> Answer {
        self.call(by, Method::POST, path, Some(body)).await
    }

    /// An action without arguments: no body at all.
    pub async fn act(&self, by: &Person, path: &str) -> Answer {
        self.call(by, Method::POST, path, None).await
    }

    pub async fn patch(&self, by: &Person, path: &str, body: Value) -> Answer {
        self.call(by, Method::PATCH, path, Some(body)).await
    }

    pub async fn delete(&self, by: &Person, path: &str) -> Answer {
        self.call(by, Method::DELETE, path, None).await
    }

    pub async fn register(&self, by: &Person, name: &str) -> String {
        let id = OrganizationId::generate().to_string();
        let body = json!({ "data": {
            "type": "organizations", "id": id, "attributes": { "name": name },
        } });
        self.post(by, "/organizations", body).await.ok();
        id
    }

    /// Adds `who` and answers the membership's id.
    pub async fn join(&self, by: &Person, organization: &str, who: &Person) -> String {
        let body = membership(organization, &who.email, "member");
        let made = self.post(by, "/memberships", body).await.ok();
        made["data"]["id"].as_str().unwrap().to_owned()
    }

    /// A published activity, tomorrow.
    pub async fn activity(
        &self,
        by: &Person,
        organization: &str,
        title: &str,
        places: u32,
    ) -> String {
        let body = activity(organization, title, &self.in_hours(24), places);
        let made = self.post(by, "/activities", body).await.ok();
        let id = made["data"]["id"].as_str().unwrap().to_owned();
        let publish = format!("/activities/{id}/publish");
        self.act(by, &publish).await.ok();
        id
    }

    pub async fn sign_up(&self, by: &Person, activity: &str) -> Answer {
        self.post(by, "/sign-ups", sign_up(activity)).await
    }

    /// Runs the event handler over everything published so far, twice: an
    /// event can be delivered again.
    pub async fn deliver_events(&self) {
        let release = ReleaseMemberHandler::new(self.activities.clone(), self.clock.clone());
        let handler = ReleaseFormerMember::new(Arc::new(release));
        for _ in 0..2 {
            for envelope in self.organizations.outbox() {
                if handler.events().contains(&envelope.name.as_str()) {
                    handler.handle(&envelope).await.unwrap();
                }
            }
        }
    }
}

pub fn membership(organization: &str, email: &str, role: &str) -> Value {
    json!({ "data": {
        "type": "memberships",
        "id": MembershipId::generate(),
        "attributes": { "email": email, "role": role },
        "relationships": {
            "organization": { "data": { "type": "organizations", "id": organization } },
        },
    } })
}

pub fn activity(organization: &str, title: &str, starts_at: &str, places: u32) -> Value {
    json!({ "data": {
        "type": "activities",
        "id": ActivityId::generate(),
        "attributes": { "title": title, "startsAt": starts_at, "endsAt": null, "places": places },
        "relationships": {
            "organization": { "data": { "type": "organizations", "id": organization } },
        },
    } })
}

pub fn sign_up(activity: &str) -> Value {
    json!({ "data": {
        "type": "sign-ups",
        "id": SignUpId::generate(),
        "relationships": {
            "activity": { "data": { "type": "activities", "id": activity } },
        },
    } })
}

/// One attribute of every resource of a list, in order.
pub fn each<'a>(body: &'a Value, attribute: &str) -> Vec<&'a str> {
    let resources = body["data"].as_array().unwrap().iter();
    resources
        .map(|r| r["attributes"][attribute].as_str().unwrap())
        .collect()
}
