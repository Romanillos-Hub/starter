//! In-memory repository and read model: the fake of component tests, held to
//! the same contract suite as the SQL ones.
use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;

use app::{
    io::{MembershipView, OrganizationView},
    query::OrganizationReadModel,
};
use common::{
    messaging::{Envelope, to_envelopes},
    paginate::{Cursor, Page, PageRequest},
};
use domain::{
    Actor, Role,
    organization::{
        Member, MemberRole, Membership, MembershipId, MembershipRemoveFn, MembershipUpdateFn,
        Organization, OrganizationError, OrganizationEvent, OrganizationId, OrganizationRepository,
        OrganizationUpdateFn,
    },
};

#[derive(Default)]
pub struct OrganizationMemoryRepository {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    organizations: HashMap<OrganizationId, Organization>,
    memberships: HashMap<MembershipId, Membership>,
    outbox: Vec<Envelope>,
}

impl State {
    fn of(&self, id: OrganizationId, actor: &Actor) -> Option<&Membership> {
        let mut all = self.memberships.values();
        all.find(|m| m.organization() == id && m.user() == actor.id)
    }

    /// The membership, and whether anyone else manages the organization.
    fn membership(
        &self,
        member: &Member,
        id: MembershipId,
    ) -> Result<(Membership, bool), OrganizationError> {
        let found = self.memberships.get(&id);
        let membership = found
            .filter(|m| m.organization() == member.organization)
            .ok_or(OrganizationError::MembershipNotFound)?;
        let others = self.memberships.values().any(|m| {
            m.organization() == member.organization
                && m.role() == MemberRole::Manager
                && m.id() != id
        });
        Ok((membership.clone(), others))
    }
}

impl OrganizationMemoryRepository {
    /// Events "published" so far, for assertions in tests.
    pub fn outbox(&self) -> Vec<Envelope> {
        self.state.lock().unwrap().outbox.clone()
    }

    /// What SQL asks with an `EXISTS`.
    pub(crate) fn has_membership(&self, id: MembershipId) -> bool {
        self.state.lock().unwrap().memberships.contains_key(&id)
    }
}

#[async_trait]
impl OrganizationRepository for OrganizationMemoryRepository {
    async fn add(
        &self,
        organization: &Organization,
        manager: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        let mut state = self.state.lock().unwrap();
        if state.organizations.contains_key(&organization.id()) {
            return Err(OrganizationError::AlreadyExists);
        }
        let id = organization.id();
        state.organizations.insert(id, organization.clone());
        state.memberships.insert(manager.id(), manager.clone());
        state.outbox.extend(to_envelopes(events));
        Ok(())
    }

    async fn member(&self, id: OrganizationId, actor: &Actor) -> Result<Member, OrganizationError> {
        let state = self.state.lock().unwrap();
        if !state.organizations.contains_key(&id) {
            return Err(OrganizationError::NotFound);
        }
        Member::resolve(id, actor, state.of(id, actor).map(|m| (m.id(), m.role())))
    }

    async fn update(
        &self,
        member: &Member,
        f: OrganizationUpdateFn<'_>,
    ) -> Result<Organization, OrganizationError> {
        // Holding the lock for the whole update is this backend's transaction.
        let mut state = self.state.lock().unwrap();
        let stored = state.organizations.get(&member.organization);
        let mut organization = stored.ok_or(OrganizationError::NotFound)?.clone();
        let events = f(&mut organization)?; // on error the working copy is discarded
        let id = organization.id();
        state.organizations.insert(id, organization.clone());
        state.outbox.extend(to_envelopes(&events));
        Ok(organization)
    }

    async fn add_membership(
        &self,
        membership: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        let mut state = self.state.lock().unwrap();
        if state.memberships.contains_key(&membership.id()) {
            return Err(OrganizationError::MembershipAlreadyExists);
        }
        let (organization, user) = (membership.organization(), membership.user());
        let mut all = state.memberships.values();
        if all.any(|m| m.organization() == organization && m.user() == user) {
            return Err(OrganizationError::AlreadyMember);
        }
        let id = membership.id();
        state.memberships.insert(id, membership.clone());
        state.outbox.extend(to_envelopes(events));
        Ok(())
    }

    async fn organization_of(&self, id: MembershipId) -> Result<OrganizationId, OrganizationError> {
        let state = self.state.lock().unwrap();
        let found = state.memberships.get(&id);
        found
            .map(Membership::organization)
            .ok_or(OrganizationError::MembershipNotFound)
    }

    async fn update_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipUpdateFn<'_>,
    ) -> Result<Membership, OrganizationError> {
        let mut state = self.state.lock().unwrap();
        let (mut membership, others_manage) = state.membership(member, id)?;
        let events = f(&mut membership, others_manage)?;
        state.memberships.insert(id, membership.clone());
        state.outbox.extend(to_envelopes(&events));
        Ok(membership)
    }

    async fn remove_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipRemoveFn<'_>,
    ) -> Result<(), OrganizationError> {
        let mut state = self.state.lock().unwrap();
        let (membership, others_manage) = state.membership(member, id)?;
        let events = f(&membership, others_manage)?;
        state.memberships.remove(&id);
        state.outbox.extend(to_envelopes(&events));
        Ok(())
    }
}

#[async_trait]
impl OrganizationReadModel for OrganizationMemoryRepository {
    async fn organizations_of(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<OrganizationView>, OrganizationError> {
        let position = |o: &OrganizationView| Cursor {
            at: o.created_at,
            id: o.id.as_uuid(),
        };
        let state = self.state.lock().unwrap();
        let mut organizations: Vec<_> = state
            .organizations
            .values()
            .filter_map(|o| {
                let role = match state.of(o.id(), actor) {
                    _ if actor.role == Role::Admin => MemberRole::Manager,
                    membership => membership?.role(),
                };
                Some(OrganizationView::new(o, role))
            })
            .filter(|o| position(o) < page.after())
            .collect();
        organizations.sort_by_key(|o| std::cmp::Reverse(position(o)));
        organizations.truncate(page.fetch() as usize);
        Ok(Page::from_fetched(page, organizations, position))
    }

    async fn organization(&self, member: &Member) -> Result<OrganizationView, OrganizationError> {
        let state = self.state.lock().unwrap();
        let found = state.organizations.get(&member.organization);
        found
            .map(|organization| OrganizationView::new(organization, member.role))
            .ok_or(OrganizationError::NotFound)
    }

    async fn memberships(
        &self,
        member: &Member,
        page: PageRequest,
    ) -> Result<Page<MembershipView>, OrganizationError> {
        let position = |m: &MembershipView| Cursor {
            at: m.created_at,
            id: m.id.as_uuid(),
        };
        let state = self.state.lock().unwrap();
        let mut memberships: Vec<_> = state
            .memberships
            .values()
            .filter(|m| m.organization() == member.organization)
            .map(MembershipView::from)
            .filter(|m| position(m) < page.after())
            .collect();
        memberships.sort_by_key(|m| std::cmp::Reverse(position(m)));
        memberships.truncate(page.fetch() as usize);
        Ok(Page::from_fetched(page, memberships, position))
    }

    async fn membership(
        &self,
        member: &Member,
        id: MembershipId,
    ) -> Result<MembershipView, OrganizationError> {
        let state = self.state.lock().unwrap();
        let (membership, _) = state.membership(member, id)?;
        Ok(MembershipView::from(&membership))
    }

    async fn memberships_by_id(
        &self,
        ids: &[MembershipId],
    ) -> Result<Vec<MembershipView>, OrganizationError> {
        let state = self.state.lock().unwrap();
        let found = ids.iter().filter_map(|id| state.memberships.get(id));
        Ok(found.map(MembershipView::from).collect())
    }
}
