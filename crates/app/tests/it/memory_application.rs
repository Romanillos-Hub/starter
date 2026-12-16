//! `Application` built over the memory adapters, with a clock that only
//! moves when a test says so, and the shortcuts the tests share.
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
    command::{CreateUser, UploadFile, WriteNote},
    token_issuer::TokenConfig,
};
use bytes::Bytes;
use domain::{
    Actor, Role, UserId,
    file::{FileId, FileName},
    identity::{Email, Locale, PlainPassword, RoleName},
    note::{Body, NoteId, Title},
};
use time::OffsetDateTime;
use uuid::Uuid;

pub const PASSWORD: &str = "correct horse battery staple";

/// Moves only when a test says so, one second at a time.
pub struct TestClock(AtomicI64);

impl Clock for TestClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(self.0.load(Ordering::SeqCst)).unwrap()
    }
}

pub struct MemoryApplication {
    pub app: Application,
    pub notes: Arc<NoteMemoryRepository>,
    pub files: Arc<FileMemoryRepository>,
    pub storage: Arc<StorageMemory>,
    pub clock: Arc<TestClock>,
    _dir: tempfile::TempDir,
}

impl MemoryApplication {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let signer =
            TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), "iss", "aud")
                .unwrap();
        let notes = Arc::new(NoteMemoryRepository::default());
        let files = Arc::new(FileMemoryRepository::default());
        let organizations = Arc::new(OrganizationMemoryRepository::default());
        let activities = Arc::new(ActivityMemoryRepository::new(organizations.clone()));
        let storage = Arc::new(StorageMemory::new());
        let identity = Arc::new(IdentityMemoryStore::default());
        let clock = Arc::new(TestClock(AtomicI64::new(1_700_000_000)));
        let app = Application::new(Outputs {
            notes: notes.clone(),
            note_read: notes.clone(),
            files: files.clone(),
            file_read: files.clone(),
            organizations: organizations.clone(),
            organizations_read: organizations.clone(),
            activities: activities.clone(),
            activities_read: activities.clone(),
            storage: storage.clone(),
            clock: clock.clone(),
            identity: IdentityOutputs {
                users: identity.clone(),
                refresh: identity,
                hasher: Arc::new(PasswordHasherArgon2),
                signer: Arc::new(signer),
                random: Arc::new(RandomBytesOs),
                tokens: TokenConfig::default(),
            },
        });
        Self {
            app,
            notes,
            files,
            storage,
            clock,
            _dir: dir,
        }
    }

    pub fn tick(&self) {
        self.clock.0.fetch_add(1, Ordering::SeqCst);
    }

    /// A user with `roles` and `PASSWORD`; returns their id and email.
    pub async fn create_user(&self, roles: &[&str]) -> (UserId, String) {
        let id = UserId::generate();
        let email = format!("{}@starter.test", Uuid::now_v7().simple());
        self.app
            .command
            .create_user
            .handle(CreateUser {
                id,
                email: Email::parse(&email).unwrap(),
                locale: Locale::parse("es").unwrap(),
                password: PlainPassword::parse(PASSWORD.into()).unwrap(),
                roles: roles.iter().map(|r| RoleName::parse(r).unwrap()).collect(),
            })
            .await
            .unwrap();
        (id, email)
    }

    pub async fn write_note(&self, by: &Actor, title: &str) -> NoteId {
        let note_id = NoteId::generate();
        self.app
            .command
            .write_note
            .handle(WriteNote {
                note_id,
                actor: *by,
                title: Title::new(title).unwrap(),
                body: Body::new("").unwrap(),
            })
            .await
            .unwrap();
        note_id
    }

    pub async fn upload_file(&self, by: &Actor, name: &str, bytes: &'static [u8]) -> FileId {
        let file_id = FileId::generate();
        self.app
            .command
            .upload_file
            .handle(UploadFile {
                file_id,
                actor: *by,
                name: FileName::new(name).unwrap(),
                bytes: Bytes::from_static(bytes),
            })
            .await
            .unwrap();
        file_id
    }
}

pub fn member() -> Actor {
    Actor {
        id: UserId::generate(),
        role: Role::Member,
    }
}

pub fn admin() -> Actor {
    Actor {
        id: UserId::generate(),
        role: Role::Admin,
    }
}
