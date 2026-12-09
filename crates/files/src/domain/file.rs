//! The `StoredFile` aggregate: the facts about one file a person uploaded.
//! The bytes are not here; `blob` names the stored object that holds them.
//! Fields are private and this module is the only place that can build or
//! change one, so an invalid file record cannot exist.
use time::OffsetDateTime;
use uuid::Uuid;

use super::events::{FileDeleted, FileEvent, FileReplaced, FileUploaded};

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// One error enum per bounded context. `slug()` is the stable identifier the
/// frontend translates (listed in `api/openapi/files.yaml`); `kind()` is all
/// a port needs to pick a status code.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("a file needs a name")]
    NameRequired,
    #[error("the file name can have at most {max} characters", max = FileName::MAX_CHARS)]
    NameTooLong,
    #[error("the file is empty")]
    Empty,
    /// The limit is configuration (`UPLOAD_MAX_BYTES`), so it travels with
    /// the error.
    #[error("a file can have at most {max} bytes")]
    TooLarge { max: u64 },
    #[error("the request has no file")]
    Missing,
    #[error("a file with this id already exists")]
    AlreadyExists,
    /// Also the answer for a file that exists but the actor may not see:
    /// to anyone but its owner and admins it does not exist.
    #[error("file not found")]
    NotFound,
    /// A signed link that was valid once and has expired.
    #[error("the link has expired")]
    LinkExpired,
    /// Infrastructure failure surfaced by an adapter. Never built in the domain.
    #[error("infrastructure failure")]
    Infra(#[source] BoxError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    IncorrectInput,
    TooLarge,
    Conflict,
    NotFound,
    Forbidden,
    Internal,
}

impl FileError {
    pub fn slug(&self) -> &'static str {
        match self {
            Self::NameRequired => "file-name-required",
            Self::NameTooLong => "file-name-too-long",
            Self::Empty => "file-empty",
            Self::TooLarge { .. } => "file-too-large",
            Self::Missing => "file-missing",
            Self::AlreadyExists => "file-already-exists",
            Self::NotFound => "file-not-found",
            Self::LinkExpired => "file-link-expired",
            Self::Infra(_) => "internal-error",
        }
    }

    /// The values the message mentions, for the frontend's translation.
    pub fn params(&self) -> Vec<(&'static str, i64)> {
        match self {
            Self::NameTooLong => vec![("max", as_param(FileName::MAX_CHARS as u64))],
            // Bytes, and whole megabytes for a sentence a person reads.
            Self::TooLarge { max } => vec![
                ("max", as_param(*max)),
                ("maxMb", as_param((*max / 1_048_576).max(1))),
            ],
            _ => vec![],
        }
    }

    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::NameRequired | Self::NameTooLong | Self::Empty | Self::Missing => {
                ErrorKind::IncorrectInput
            }
            Self::TooLarge { .. } => ErrorKind::TooLarge,
            Self::AlreadyExists => ErrorKind::Conflict,
            Self::NotFound => ErrorKind::NotFound,
            Self::LinkExpired => ErrorKind::Forbidden,
            Self::Infra(_) => ErrorKind::Internal,
        }
    }

    pub fn infra(e: impl Into<BoxError>) -> Self {
        Self::Infra(e.into())
    }
}

fn as_param(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

// --- Value objects -------------------------------------------------------

/// Chosen by the client (a UUID, v7 recommended), so uploading can answer
/// `201` + `Location` without the command returning anything, and a retried
/// request cannot create a second file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(Uuid);

impl FileId {
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

/// The stored object that holds one version of a file's bytes. A new one
/// for every upload, so replacing never overwrites bytes that the database
/// still points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlobId(Uuid);

impl BlobId {
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

/// The `sub` of the caller's access token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UserId(Uuid);

impl UserId {
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

/// The name a file was uploaded with, as a person reads it. Only the last
/// segment of whatever path the browser sent, without control characters,
/// trimmed, 1 to 255 characters. It is data: it never becomes part of a
/// storage key or a file system path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileName(String);

impl FileName {
    pub const MAX_CHARS: usize = 255;

    pub fn new(raw: &str) -> Result<Self, FileError> {
        let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
        let clean: String = last.chars().filter(|c| !c.is_control()).collect();
        let name = clean.trim();
        if name.is_empty() || name == "." || name == ".." {
            Err(FileError::NameRequired)
        } else if name.chars().count() > Self::MAX_CHARS {
            Err(FileError::NameTooLong)
        } else {
            Ok(Self(name.to_owned()))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A media type the server decided from the bytes. Never what the client
/// said: building one is the job of the code that inspected the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentType(String);

impl ContentType {
    pub fn new(raw: &str) -> Result<Self, FileError> {
        let valid = !raw.is_empty()
            && raw.len() <= 100
            && raw.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
        if valid {
            Ok(Self(raw.to_owned()))
        } else {
            Err(FileError::infra(format!("not a content type: {raw:?}")))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Bytes, never zero: an empty upload is a mistake worth telling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteSize(u64);

impl ByteSize {
    pub fn new(bytes: u64) -> Result<Self, FileError> {
        if bytes == 0 {
            Err(FileError::Empty)
        } else {
            Ok(Self(bytes))
        }
    }
    pub fn get(self) -> u64 {
        self.0
    }
}

/// What was uploaded, already checked: the parts `upload` and `replace` need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub name: FileName,
    pub content_type: ContentType,
    pub size: ByteSize,
    pub blob: BlobId,
}

/// The roles this context knows. A role name it has never heard of grants
/// nothing: such a person is a plain member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Member,
    Admin,
}

/// Who is acting. Passed explicitly to every repository call that touches
/// a file: authorization cannot be forgotten if it is a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub id: UserId,
    pub role: Role,
}

// --- Aggregate -----------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct StoredFile {
    id: FileId,
    owner: UserId,
    content: Content,
    uploaded_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl StoredFile {
    /// Business constructor: the uploader owns the file. Called once the
    /// bytes are already in storage under `content.blob`.
    pub fn upload(
        id: FileId,
        by: &Actor,
        content: Content,
        now: OffsetDateTime,
    ) -> (Self, Vec<FileEvent>) {
        let event = FileEvent::Uploaded(FileUploaded {
            file_id: id.as_uuid(),
            owner_id: by.id.as_uuid(),
            blob_id: content.blob.as_uuid(),
        });
        let file = Self {
            id,
            owner: by.id,
            content,
            uploaded_at: now,
            updated_at: now,
        };
        (file, vec![event])
    }

    /// Rehydration constructor, for repositories only. It trusts stored data
    /// and runs no business rules.
    pub fn rehydrate(
        id: FileId,
        owner: UserId,
        content: Content,
        uploaded_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            owner,
            content,
            uploaded_at,
            updated_at,
        }
    }

    /// Point the file at new bytes (already stored under `content.blob`),
    /// with the new name, type and size. The previous object is now
    /// unreferenced: the event names it so a handler removes it.
    pub fn replace(&mut self, by: &Actor, content: Content, now: OffsetDateTime) -> Vec<FileEvent> {
        let old_blob = self.content.blob;
        let blob = content.blob;
        self.content = content;
        self.updated_at = now;
        vec![FileEvent::Replaced(FileReplaced {
            file_id: self.id.as_uuid(),
            replaced_by: by.id.as_uuid(),
            old_blob_id: old_blob.as_uuid(),
            blob_id: blob.as_uuid(),
        })]
    }

    /// The fact that results from deleting this file. The repository
    /// removes the row and stores this event in the same transaction; a
    /// handler then removes the bytes.
    pub fn delete(&self, by: &Actor) -> Vec<FileEvent> {
        vec![FileEvent::Deleted(FileDeleted {
            file_id: self.id.as_uuid(),
            owner_id: self.owner.as_uuid(),
            deleted_by: by.id.as_uuid(),
            blob_id: self.content.blob.as_uuid(),
        })]
    }

    pub fn id(&self) -> FileId {
        self.id
    }
    pub fn owner(&self) -> UserId {
        self.owner
    }
    pub fn content(&self) -> &Content {
        &self.content
    }
    pub fn uploaded_at(&self) -> OffsetDateTime {
        self.uploaded_at
    }
    pub fn updated_at(&self) -> OffsetDateTime {
        self.updated_at
    }
}

// --- Access policy -------------------------------------------------------

/// The owner and admins may see and change a file.
pub fn may_access(actor: &Actor, owner: UserId) -> bool {
    actor.role == Role::Admin || actor.id == owner
}

/// Repositories call this on every read and write. Refusal is `NotFound`,
/// never "forbidden": ids of other people's files cannot be probed.
pub fn can_access(actor: &Actor, file: &StoredFile) -> Result<(), FileError> {
    if may_access(actor, file.owner) {
        Ok(())
    } else {
        Err(FileError::NotFound)
    }
}

// --- Repository port -----------------------------------------------------

/// Synchronous on purpose: it runs while the database transaction is open,
/// so it must not do I/O. Store the bytes before calling `update`.
pub type UpdateFn<'a> =
    Box<dyn FnOnce(&mut StoredFile) -> Result<Vec<FileEvent>, FileError> + Send + 'a>;

/// Decides the events of a deletion, given the file about to be removed.
pub type DeleteFn<'a> =
    Box<dyn FnOnce(&StoredFile) -> Result<Vec<FileEvent>, FileError> + Send + 'a>;

#[async_trait::async_trait]
pub trait FileRepository: Send + Sync {
    /// Persist a new file and its events atomically. `AlreadyExists` if the
    /// id is taken (by anyone).
    async fn add(&self, file: &StoredFile, events: &[FileEvent]) -> Result<(), FileError>;

    /// `NotFound` if missing or if `actor` may not access it.
    async fn get(&self, id: FileId, actor: &Actor) -> Result<StoredFile, FileError>;

    /// In ONE transaction: lock + load, authorize, run `f`, save the file
    /// and append the returned events to the outbox. If `f` fails, nothing
    /// is written.
    async fn update(&self, id: FileId, actor: &Actor, f: UpdateFn<'_>) -> Result<(), FileError>;

    /// In ONE transaction: lock + load, authorize, run `f`, delete the row
    /// and append the returned events.
    async fn delete(&self, id: FileId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), FileError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(role: Role) -> Actor {
        Actor {
            id: UserId::from_uuid(Uuid::now_v7()),
            role,
        }
    }

    fn content(name: &str, size: u64) -> Content {
        Content {
            name: FileName::new(name).unwrap(),
            content_type: ContentType::new("text/plain; charset=utf-8").unwrap(),
            size: ByteSize::new(size).unwrap(),
            blob: BlobId::generate(),
        }
    }

    fn now() -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }

    #[test]
    fn a_name_is_the_last_path_segment_without_control_characters() {
        assert_eq!(FileName::new("acta.pdf").unwrap().as_str(), "acta.pdf");
        assert_eq!(
            FileName::new("C:\\Users\\ana\\informe año.pdf")
                .unwrap()
                .as_str(),
            "informe año.pdf"
        );
        assert_eq!(
            FileName::new("../../etc/passwd").unwrap().as_str(),
            "passwd"
        );
        assert_eq!(
            FileName::new("  a\u{0}b\r\n.txt ").unwrap().as_str(),
            "ab.txt"
        );
        for blank in ["", "   ", "dir/", "..", "a/.", "\u{7}"] {
            assert!(
                matches!(FileName::new(blank), Err(FileError::NameRequired)),
                "{blank:?}"
            );
        }
        assert!(FileName::new(&"ñ".repeat(255)).is_ok(), "chars, not bytes");
        let too_long = FileName::new(&"a".repeat(256)).unwrap_err();
        assert!(matches!(too_long, FileError::NameTooLong));
        assert_eq!(too_long.params(), vec![("max", 255)]);
    }

    // scenario: files / Un archivo vacío no se sube
    #[test]
    fn an_empty_file_is_refused() {
        let err = ByteSize::new(0).unwrap_err();
        assert!(matches!(err, FileError::Empty));
        assert_eq!(err.slug(), "file-empty");
        assert_eq!(ByteSize::new(1).unwrap().get(), 1);
    }

    #[test]
    fn too_large_carries_the_configured_limit() {
        let err = FileError::TooLarge { max: 10_485_760 };
        assert_eq!(err.slug(), "file-too-large");
        assert_eq!(err.kind(), ErrorKind::TooLarge);
        assert_eq!(err.params(), vec![("max", 10_485_760), ("maxMb", 10)]);
    }

    #[test]
    fn uploading_makes_the_uploader_the_owner_and_records_it() {
        let ana = person(Role::Member);
        let at = now();
        let c = content("acta.txt", 12);
        let (file, events) = StoredFile::upload(FileId::generate(), &ana, c.clone(), at);
        assert_eq!(file.owner(), ana.id);
        assert_eq!(file.content(), &c);
        assert_eq!((file.uploaded_at(), file.updated_at()), (at, at));
        assert_eq!(
            events,
            vec![FileEvent::Uploaded(FileUploaded {
                file_id: file.id().as_uuid(),
                owner_id: ana.id.as_uuid(),
                blob_id: c.blob.as_uuid(),
            })]
        );
    }

    #[test]
    fn replacing_points_at_the_new_bytes_and_names_the_old_ones() {
        let ana = person(Role::Member);
        let (mut file, _) =
            StoredFile::upload(FileId::generate(), &ana, content("a.txt", 1), now());
        let old = file.content().blob;
        let later = file.uploaded_at() + time::Duration::seconds(5);
        let new = content("b.pdf", 2);
        let events = file.replace(&ana, new.clone(), later);
        assert_eq!(file.content(), &new);
        assert_eq!(file.updated_at(), later);
        assert_eq!(
            events,
            vec![FileEvent::Replaced(FileReplaced {
                file_id: file.id().as_uuid(),
                replaced_by: ana.id.as_uuid(),
                old_blob_id: old.as_uuid(),
                blob_id: new.blob.as_uuid(),
            })]
        );
    }

    #[test]
    fn deleting_names_the_bytes_to_remove() {
        let ana = person(Role::Member);
        let admin = person(Role::Admin);
        let (file, _) = StoredFile::upload(FileId::generate(), &ana, content("a.txt", 1), now());
        assert_eq!(
            file.delete(&admin),
            vec![FileEvent::Deleted(FileDeleted {
                file_id: file.id().as_uuid(),
                owner_id: ana.id.as_uuid(),
                deleted_by: admin.id.as_uuid(),
                blob_id: file.content().blob.as_uuid(),
            })]
        );
    }

    #[test]
    fn only_the_owner_and_admins_may_access_a_file() {
        let ana = person(Role::Member);
        let (file, _) = StoredFile::upload(FileId::generate(), &ana, content("a.txt", 1), now());
        assert!(can_access(&ana, &file).is_ok());
        assert!(can_access(&person(Role::Admin), &file).is_ok());
        assert!(matches!(
            can_access(&person(Role::Member), &file),
            Err(FileError::NotFound)
        ));
    }
}
