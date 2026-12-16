//! In-memory repository and read model: the fake of component tests, held to
//! the same contract suite as the SQL ones.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use time::OffsetDateTime;
use uuid::Uuid;

use app::{
    io::{ActivityView, SignUpView},
    query::{ActivityReadModel, ActivitySort},
};
use common::{
    messaging::{Envelope, to_envelopes},
    paginate::{Cursor, Page, PageRequest, SortKey, SortedCursor, SortedRequest, sort_text},
};
use domain::{
    Actor,
    activity::{
        Activity, ActivityError, ActivityEvent, ActivityId, ActivityRepository, ActivityState,
        ActivityUpdateFn, Held, SignUp, SignUpFn, SignUpId, SignUpState, SignUpUpdateFn,
    },
    organization::{Member, MembershipId, OrganizationId},
};

use crate::organization::OrganizationMemoryRepository;

pub struct ActivityMemoryRepository {
    /// The other tables of the "database", which SQL would join.
    organizations: Arc<OrganizationMemoryRepository>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    activities: HashMap<ActivityId, Activity>,
    sign_ups: HashMap<SignUpId, SignUp>,
    outbox: Vec<Envelope>,
}

impl State {
    fn activity(&self, member: &Member, id: ActivityId) -> Result<Activity, ActivityError> {
        let found = self.activities.get(&id);
        found
            .filter(|a| a.organization() == member.organization)
            .cloned()
            .ok_or(ActivityError::NotFound)
    }

    fn sign_up(&self, member: &Member, id: SignUpId) -> Result<SignUp, ActivityError> {
        let found = self.sign_ups.get(&id).cloned();
        let sign_up = found.ok_or(ActivityError::SignUpNotFound)?;
        sign_up.must_be_visible(member)?;
        Ok(sign_up)
    }

    fn page(&self, page: PageRequest, wanted: impl Fn(&SignUp) -> bool) -> Page<SignUpView> {
        let position = |s: &SignUpView| Cursor {
            at: s.created_at,
            id: s.id.as_uuid(),
        };
        let mut sign_ups: Vec<_> = self
            .sign_ups
            .values()
            .filter(|s| wanted(s))
            .map(SignUpView::from)
            .filter(|s| position(s) < page.after())
            .collect();
        sign_ups.sort_by_key(|s| std::cmp::Reverse(position(s)));
        sign_ups.truncate(page.fetch() as usize);
        Page::from_fetched(page, sign_ups, position)
    }
}

/// What an activity is ordered by.
fn position(field: ActivitySort, activity: &ActivityView) -> (SortKey, Uuid) {
    let key = match field {
        ActivitySort::StartsAt => SortKey::Time(activity.starts_at),
        ActivitySort::Title => SortKey::Text(sort_text(&activity.title)),
    };
    (key, activity.id.as_uuid())
}

impl ActivityMemoryRepository {
    pub fn new(organizations: Arc<OrganizationMemoryRepository>) -> Self {
        Self {
            organizations,
            state: Mutex::default(),
        }
    }

    /// Events "published" so far, for assertions in tests.
    pub fn outbox(&self) -> Vec<Envelope> {
        self.state.lock().unwrap().outbox.clone()
    }
}

#[async_trait]
impl ActivityRepository for ActivityMemoryRepository {
    async fn add(
        &self,
        activity: &Activity,
        events: &[ActivityEvent],
    ) -> Result<(), ActivityError> {
        let mut state = self.state.lock().unwrap();
        if state.activities.contains_key(&activity.id()) {
            return Err(ActivityError::AlreadyExists);
        }
        state.activities.insert(activity.id(), activity.clone());
        state.outbox.extend(to_envelopes(events));
        Ok(())
    }

    async fn organization_of(&self, id: ActivityId) -> Result<OrganizationId, ActivityError> {
        let state = self.state.lock().unwrap();
        let found = state.activities.get(&id);
        found
            .map(Activity::organization)
            .ok_or(ActivityError::NotFound)
    }

    async fn update(
        &self,
        member: &Member,
        id: ActivityId,
        f: ActivityUpdateFn<'_>,
    ) -> Result<Activity, ActivityError> {
        // Holding the lock for the whole update is this backend's transaction.
        let mut state = self.state.lock().unwrap();
        let mut activity = state.activity(member, id)?;
        activity.must_be_visible(member)?;
        let events = f(&mut activity)?; // on error the working copy is discarded
        state.activities.insert(id, activity.clone());
        state.outbox.extend(to_envelopes(&events));
        Ok(activity)
    }

    async fn sign_up(
        &self,
        member: &Member,
        id: ActivityId,
        f: SignUpFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let mut state = self.state.lock().unwrap();
        let mut activity = state.activity(member, id)?;
        let (sign_up, events) = f(&mut activity)?;
        if state.sign_ups.contains_key(&sign_up.id) {
            return Err(ActivityError::SignUpAlreadyExists);
        }
        if state.sign_ups.values().any(|s| {
            s.activity == id && s.user == sign_up.user && s.state == SignUpState::Confirmed
        }) {
            return Err(ActivityError::AlreadySignedUp);
        }
        state.sign_ups.insert(sign_up.id, sign_up.clone());
        state.activities.insert(id, activity);
        state.outbox.extend(to_envelopes(&events));
        Ok(sign_up)
    }

    async fn organization_of_sign_up(&self, id: SignUpId) -> Result<OrganizationId, ActivityError> {
        let state = self.state.lock().unwrap();
        let found = state.sign_ups.get(&id);
        found
            .map(|s| s.organization)
            .ok_or(ActivityError::SignUpNotFound)
    }

    async fn update_sign_up(
        &self,
        member: &Member,
        id: SignUpId,
        f: SignUpUpdateFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let mut state = self.state.lock().unwrap();
        let mut sign_up = state.sign_up(member, id)?;
        let mut activity = state.activity(member, sign_up.activity)?;
        let events = f(&mut sign_up, &mut activity)?;
        state.sign_ups.insert(id, sign_up.clone());
        state.activities.insert(activity.id(), activity);
        state.outbox.extend(to_envelopes(&events));
        Ok(sign_up)
    }

    async fn held_by(
        &self,
        membership: MembershipId,
        now: OffsetDateTime,
    ) -> Result<Held, ActivityError> {
        let state = self.state.lock().unwrap();
        let leads = state
            .activities
            .values()
            .filter(|a| a.leader() == Some(membership) && a.state() != ActivityState::Cancelled);
        let sign_ups = state.sign_ups.values().filter(|s| {
            s.participant == membership
                && s.state == SignUpState::Confirmed
                && state.activities[&s.activity].schedule().starts_at() > now
        });
        Ok(Held {
            leads: leads.map(Activity::id).collect(),
            sign_ups: sign_ups.map(|s| s.id).collect(),
        })
    }
}

#[async_trait]
impl ActivityReadModel for ActivityMemoryRepository {
    async fn activities(
        &self,
        member: &Member,
        state: Option<ActivityState>,
        page: &SortedRequest<ActivitySort>,
    ) -> Result<Page<ActivityView, SortedCursor>, ActivityError> {
        let stored = self.state.lock().unwrap();
        let activities = stored
            .activities
            .values()
            .filter(|a| a.must_be_visible(member).is_ok())
            .filter(|a| state.is_none_or(|state| a.state() == state))
            .map(ActivityView::from)
            .collect();
        Ok(page.page_of_all(activities, position))
    }

    async fn activity(
        &self,
        member: &Member,
        id: ActivityId,
    ) -> Result<ActivityView, ActivityError> {
        let activity = self.state.lock().unwrap().activity(member, id)?;
        activity.must_be_visible(member)?;
        Ok(ActivityView::from(&activity))
    }

    async fn activities_by_id(
        &self,
        ids: &[ActivityId],
    ) -> Result<Vec<ActivityView>, ActivityError> {
        let state = self.state.lock().unwrap();
        let found = ids.iter().filter_map(|id| state.activities.get(id));
        Ok(found.map(ActivityView::from).collect())
    }

    async fn sign_ups_of(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<SignUpView>, ActivityError> {
        let state = self.state.lock().unwrap();
        Ok(state.page(page, |s| {
            s.user == actor.id && self.organizations.has_membership(s.participant)
        }))
    }

    async fn sign_ups_for(
        &self,
        member: &Member,
        activity: ActivityId,
        page: PageRequest,
    ) -> Result<Page<SignUpView>, ActivityError> {
        let state = self.state.lock().unwrap();
        Ok(state.page(page, |s| {
            s.activity == activity && s.must_be_visible(member).is_ok()
        }))
    }

    async fn sign_up(&self, member: &Member, id: SignUpId) -> Result<SignUpView, ActivityError> {
        let sign_up = self.state.lock().unwrap().sign_up(member, id)?;
        Ok(SignUpView::from(&sign_up))
    }
}
