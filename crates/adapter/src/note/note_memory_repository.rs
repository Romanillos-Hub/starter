//! In-memory repository and read model: for domain-first development and as
//! the fake in component tests. It passes the same contract suite as the SQL
//! ones; otherwise tests built on it would prove nothing.
use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;
use common::messaging::Envelope;

use app::{io::NoteView, query::NoteReadModel};
use common::{
    messaging::to_envelopes,
    paginate::{Cursor, Page, PageRequest},
};
use domain::{
    Actor, Role,
    note::{
        DeleteFn, Note, NoteError, NoteEvent, NoteId, NoteRepository, UpdateFn, can_access,
        may_access,
    },
};

#[derive(Default)]
pub struct NoteMemoryRepository {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    notes: HashMap<NoteId, Note>,
    outbox: Vec<Envelope>,
}

impl NoteMemoryRepository {
    /// Events "published" so far, for assertions in tests.
    pub fn outbox(&self) -> Vec<Envelope> {
        self.state.lock().unwrap().outbox.clone()
    }
}

fn view(note: &Note) -> NoteView {
    NoteView {
        id: note.id(),
        owner_id: note.owner(),
        title: note.title().as_str().to_owned(),
        body: note.body().as_str().to_owned(),
        created_at: note.created_at(),
        updated_at: note.updated_at(),
    }
}

#[async_trait]
impl NoteRepository for NoteMemoryRepository {
    async fn add(&self, note: &Note, events: &[NoteEvent]) -> Result<(), NoteError> {
        let mut state = self.state.lock().unwrap();
        if state.notes.contains_key(&note.id()) {
            return Err(NoteError::AlreadyExists);
        }
        state.notes.insert(note.id(), note.clone());
        state.outbox.extend(to_envelopes(events));
        Ok(())
    }

    async fn get(&self, id: NoteId, actor: &Actor) -> Result<Note, NoteError> {
        let state = self.state.lock().unwrap();
        let note = state.notes.get(&id).ok_or(NoteError::NotFound)?;
        can_access(actor, note)?;
        Ok(note.clone())
    }

    async fn update(&self, id: NoteId, actor: &Actor, f: UpdateFn<'_>) -> Result<(), NoteError> {
        // Holding the lock for the whole update is this backend's transaction.
        let mut state = self.state.lock().unwrap();
        let mut note = state.notes.get(&id).ok_or(NoteError::NotFound)?.clone();
        can_access(actor, &note)?;
        let events = f(&mut note)?; // on error the working copy is discarded
        state.notes.insert(id, note);
        state.outbox.extend(to_envelopes(&events));
        Ok(())
    }

    async fn delete(&self, id: NoteId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), NoteError> {
        let mut state = self.state.lock().unwrap();
        let note = state.notes.get(&id).ok_or(NoteError::NotFound)?;
        can_access(actor, note)?;
        let events = f(note)?;
        state.notes.remove(&id);
        state.outbox.extend(to_envelopes(&events));
        Ok(())
    }
}

/// Where a note is in the list: what `visible_to` orders by.
fn position(note: &NoteView) -> Cursor {
    Cursor {
        at: note.updated_at,
        id: note.id.as_uuid(),
    }
}

#[async_trait]
impl NoteReadModel for NoteMemoryRepository {
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<NoteView>, NoteError> {
        let state = self.state.lock().unwrap();
        let mut notes: Vec<NoteView> = state
            .notes
            .values()
            .filter(|n| actor.role == Role::Admin || n.owner() == actor.id)
            .map(view)
            .filter(|n| position(n) < page.after())
            .collect();
        notes.sort_by_key(|n| std::cmp::Reverse(position(n)));
        notes.truncate(page.fetch() as usize);
        Ok(Page::from_fetched(page, notes, position))
    }

    async fn by_id(&self, id: NoteId, actor: &Actor) -> Result<NoteView, NoteError> {
        let state = self.state.lock().unwrap();
        match state.notes.get(&id) {
            Some(note) if may_access(actor, note.owner()) => Ok(view(note)),
            _ => Err(NoteError::NotFound),
        }
    }
}
