//! In-memory repository and read model: for domain-first development and as
//! the fake in component tests. It passes the same contract suite as the SQL
//! ones; otherwise tests built on it would prove nothing.
use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;
use common::messaging::Envelope;

use app::{io::FileView, query::FileReadModel};
use common::{
    messaging::to_envelopes,
    paginate::{Cursor, Page, PageRequest},
};
use domain::{
    Actor, Role,
    file::{
        DeleteFn, FileError, FileEvent, FileId, FileRepository, StoredFile, UpdateFn, can_access,
        may_access,
    },
};

#[derive(Default)]
pub struct FileMemoryRepository {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    files: HashMap<FileId, StoredFile>,
    outbox: Vec<Envelope>,
}

impl FileMemoryRepository {
    /// Events "published" so far, for assertions in tests.
    pub fn outbox(&self) -> Vec<Envelope> {
        self.state.lock().unwrap().outbox.clone()
    }
}

#[async_trait]
impl FileRepository for FileMemoryRepository {
    async fn add(&self, file: &StoredFile, events: &[FileEvent]) -> Result<(), FileError> {
        let mut state = self.state.lock().unwrap();
        if state.files.contains_key(&file.id()) {
            return Err(FileError::AlreadyExists);
        }
        state.files.insert(file.id(), file.clone());
        state.outbox.extend(to_envelopes(events));
        Ok(())
    }

    async fn get(&self, id: FileId, actor: &Actor) -> Result<StoredFile, FileError> {
        let state = self.state.lock().unwrap();
        let file = state.files.get(&id).ok_or(FileError::NotFound)?;
        can_access(actor, file)?;
        Ok(file.clone())
    }

    async fn update(&self, id: FileId, actor: &Actor, f: UpdateFn<'_>) -> Result<(), FileError> {
        // Holding the lock for the whole update is this backend's transaction.
        let mut state = self.state.lock().unwrap();
        let mut file = state.files.get(&id).ok_or(FileError::NotFound)?.clone();
        can_access(actor, &file)?;
        let events = f(&mut file)?; // on error the working copy is discarded
        state.files.insert(id, file);
        state.outbox.extend(to_envelopes(&events));
        Ok(())
    }

    async fn delete(&self, id: FileId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), FileError> {
        let mut state = self.state.lock().unwrap();
        let file = state.files.get(&id).ok_or(FileError::NotFound)?;
        can_access(actor, file)?;
        let events = f(file)?;
        state.files.remove(&id);
        state.outbox.extend(to_envelopes(&events));
        Ok(())
    }
}

/// Where a file is in the list: what `visible_to` orders by.
fn position(file: &FileView) -> Cursor {
    Cursor {
        at: file.updated_at,
        id: file.id.as_uuid(),
    }
}

#[async_trait]
impl FileReadModel for FileMemoryRepository {
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<FileView>, FileError> {
        let state = self.state.lock().unwrap();
        let mut files: Vec<FileView> = state
            .files
            .values()
            .filter(|f| actor.role == Role::Admin || f.owner() == actor.id)
            .map(view)
            .filter(|f| position(f) < page.after())
            .collect();
        files.sort_by_key(|f| std::cmp::Reverse(position(f)));
        files.truncate(page.fetch() as usize);
        Ok(Page::from_fetched(page, files, position))
    }

    async fn by_id(&self, id: FileId, actor: &Actor) -> Result<FileView, FileError> {
        let state = self.state.lock().unwrap();
        match state.files.get(&id) {
            Some(file) if may_access(actor, file.owner()) => Ok(view(file)),
            _ => Err(FileError::NotFound),
        }
    }
}

fn view(file: &StoredFile) -> FileView {
    let c = file.content();
    FileView {
        id: file.id(),
        owner_id: file.owner(),
        name: c.name.as_str().to_owned(),
        content_type: c.content_type.as_str().to_owned(),
        size: c.size.get(),
        blob_id: c.blob,
        uploaded_at: file.uploaded_at(),
        updated_at: file.updated_at(),
    }
}
