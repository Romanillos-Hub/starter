use uuid::Uuid;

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
