//! The contract suite of organizations and memberships: see `note.rs`. The
//! backends made here hold the activities too, for `activity.rs`.
use std::{any::Any, sync::Arc};

use adapter::{activity::ActivityMemoryRepository, organization::OrganizationMemoryRepository};
use app::{
    io::{MembershipView, OrganizationView},
    query::{ActivityReadModel, OrganizationReadModel},
};
use common::{clock::truncate_to_micros, paginate::PageRequest};
use domain::{
    Actor, Role, UserId,
    activity::ActivityRepository,
    organization::{
        Member, MemberRole, Membership, MembershipId, Organization, OrganizationError,
        OrganizationEvent, OrganizationId, OrganizationName, OrganizationRepository,
    },
};
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;

/// Where a backend's outbox can be read from.
pub enum Outbox {
    Memory(
        Arc<OrganizationMemoryRepository>,
        Arc<ActivityMemoryRepository>,
    ),
    // db:sqlite:begin
    Sqlite(sqlx::SqlitePool),
    // db:sqlite:end
    // db:postgres:begin
    Postgres(sqlx::PgPool),
    // db:postgres:end
    // db:libsql:begin
    Libsql(Arc<::libsql::Database>),
    // db:libsql:end
}

impl Outbox {
    /// The names of the events that mention `id` anywhere, oldest first.
    pub async fn events_about(&self, id: impl std::fmt::Display) -> Vec<String> {
        let id = id.to_string();
        match self {
            Self::Memory(organizations, activities) => organizations
                .outbox()
                .into_iter()
                .chain(activities.outbox())
                .filter(|e| e.payload.to_string().contains(&id))
                .map(|e| e.name)
                .collect(),
            // db:sqlite:begin
            Self::Sqlite(pool) => sqlx::query_scalar(
                "SELECT name FROM outbox WHERE instr(payload, ?) > 0 ORDER BY seq",
            )
            .bind(id)
            .fetch_all(pool)
            .await
            .unwrap(),
            // db:sqlite:end
            // db:postgres:begin
            Self::Postgres(pool) => sqlx::query_scalar(
                "SELECT name FROM outbox WHERE strpos(payload::text, $1) > 0 ORDER BY seq",
            )
            .bind(id)
            .fetch_all(pool)
            .await
            .unwrap(),
            // db:postgres:end
            // db:libsql:begin
            Self::Libsql(db) => {
                let conn = db.connect().unwrap();
                let mut rows = conn
                    .query(
                        "SELECT name FROM outbox WHERE instr(payload, ?1) > 0 ORDER BY seq",
                        [id],
                    )
                    .await
                    .unwrap();
                let mut names = Vec::new();
                while let Some(row) = rows.next().await.unwrap() {
                    names.push(row.get(0).unwrap());
                }
                names
            } // db:libsql:end
        }
    }
}

pub struct Backend {
    pub organizations: Arc<dyn OrganizationRepository>,
    pub organizations_read: Arc<dyn OrganizationReadModel>,
    pub activities: Arc<dyn ActivityRepository>,
    pub activities_read: Arc<dyn ActivityReadModel>,
    pub outbox: Outbox,
    _guard: Box<dyn Any + Send + Sync>,
}

pub async fn memory() -> Option<Backend> {
    let organizations = Arc::new(OrganizationMemoryRepository::default());
    let activities = Arc::new(ActivityMemoryRepository::new(organizations.clone()));
    Some(Backend {
        organizations: organizations.clone(),
        organizations_read: organizations.clone(),
        activities: activities.clone(),
        activities_read: activities.clone(),
        outbox: Outbox::Memory(organizations, activities),
        _guard: Box::new(()),
    })
}

// db:sqlite:begin
pub async fn sqlite() -> Option<Backend> {
    let dir = tempfile::tempdir().unwrap();
    let db = common::db::connect_sqlite_file(&dir.path().join("test.db"))
        .await
        .unwrap();
    let wake = Arc::new(Notify::new());
    let organizations = Arc::new(adapter::organization::OrganizationSqliteRepository::new(
        db.clone(),
        wake.clone(),
    ));
    let activities = Arc::new(adapter::activity::ActivitySqliteRepository::new(
        db.clone(),
        wake,
    ));
    Some(Backend {
        organizations: organizations.clone(),
        organizations_read: organizations,
        activities: activities.clone(),
        activities_read: activities,
        outbox: Outbox::Sqlite(db),
        _guard: Box::new(dir),
    })
}
// db:sqlite:end

// db:postgres:begin
pub async fn postgres() -> Option<Backend> {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        eprintln!("TEST_POSTGRES_URL not set: skipping Postgres contract test");
        return None;
    };
    let db = common::db::connect_postgres(&url).await.unwrap();
    let wake = Arc::new(Notify::new());
    let organizations = Arc::new(adapter::organization::OrganizationPostgresRepository::new(
        db.clone(),
        wake.clone(),
    ));
    let activities = Arc::new(adapter::activity::ActivityPostgresRepository::new(
        db.clone(),
        wake,
    ));
    Some(Backend {
        organizations: organizations.clone(),
        organizations_read: organizations,
        activities: activities.clone(),
        activities_read: activities,
        outbox: Outbox::Postgres(db),
        _guard: Box::new(()),
    })
}
// db:postgres:end

// db:libsql:begin
pub async fn libsql() -> Option<Backend> {
    let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
        eprintln!("LIBSQL_TEST_URL not set: skipping libSQL contract test");
        return None;
    };
    let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").ok();
    let db = common::db::connect_libsql(&url, token.as_deref(), true)
        .await
        .unwrap();
    let wake = Arc::new(Notify::new());
    let organizations = Arc::new(adapter::organization::OrganizationLibsqlRepository::new(
        db.clone(),
        wake.clone(),
    ));
    let activities = Arc::new(adapter::activity::ActivityLibsqlRepository::new(
        db.clone(),
        wake,
    ));
    Some(Backend {
        organizations: organizations.clone(),
        organizations_read: organizations,
        activities: activities.clone(),
        activities_read: activities,
        outbox: Outbox::Libsql(db),
        _guard: Box::new(()),
    })
}
// db:libsql:end

// --- Helpers -----------------------------------------------------------------

pub fn person(role: Role) -> Actor {
    Actor {
        id: UserId::generate(),
        role,
    }
}

pub fn t0() -> OffsetDateTime {
    truncate_to_micros(OffsetDateTime::now_utc())
}

impl Backend {
    /// A new organization, managed by `by`.
    pub async fn register(&self, by: &Actor, name: &str, at: OffsetDateTime) -> Member {
        let id = OrganizationId::generate();
        let name = OrganizationName::new(name).unwrap();
        let (organization, manager, events) =
            Organization::register(id, by.id, format!("{}@hub.test", by.id), name, at);
        self.organizations
            .add(&organization, &manager, &events)
            .await
            .unwrap();
        self.organizations.member(id, by).await.unwrap()
    }

    pub async fn join(&self, manager: &Member, who: &Actor, role: MemberRole) -> Member {
        self.try_join(manager, MembershipId::generate(), who, role, t0())
            .await
            .unwrap();
        let member = self.organizations.member(manager.organization, who).await;
        member.unwrap()
    }

    async fn try_join(
        &self,
        manager: &Member,
        id: MembershipId,
        who: &Actor,
        role: MemberRole,
        at: OffsetDateTime,
    ) -> Result<(), OrganizationError> {
        let email = format!("{}@hub.test", who.id);
        let (membership, events) = Membership::add(id, manager, who.id, email, role, at)?;
        self.organizations
            .add_membership(&membership, &events)
            .await
    }

    pub async fn leave(&self, by: &Member, id: MembershipId) -> Result<(), OrganizationError> {
        let by = *by;
        self.organizations
            .remove_membership(&by, id, Box::new(move |m, others| m.remove(&by, others)))
            .await
    }

    async fn organizations_by_page(&self, actor: &Actor, limit: u32) -> Vec<OrganizationView> {
        let (mut found, mut after) = (Vec::new(), None);
        loop {
            let request = PageRequest::new(Some(limit), after);
            let page = self.organizations_read.organizations_of(actor, request);
            let page = page.await.unwrap();
            found.extend(page.items);
            let Some(next) = page.next else { return found };
            after = Some(next.to_string().parse().unwrap());
        }
    }

    async fn members_by_page(&self, member: &Member, limit: u32) -> Vec<MembershipView> {
        let (mut found, mut after) = (Vec::new(), None);
        loop {
            let request = PageRequest::new(Some(limit), after);
            let page = self.organizations_read.memberships(member, request);
            let page = page.await.unwrap();
            found.extend(page.items);
            let Some(next) = page.next else { return found };
            after = Some(next.to_string().parse().unwrap());
        }
    }
}

// --- Cases -------------------------------------------------------------------

async fn registering_stores_the_organization_and_its_manager(b: Backend) {
    let (ana, at) = (person(Role::Member), t0());
    let member = b.register(&ana, "Vecinas de Romanillos", at).await;
    assert!(member.manages());

    let view = b.organizations_read.organization(&member).await.unwrap();
    assert_eq!(
        (view.name.as_str(), view.role, view.created_at),
        ("Vecinas de Romanillos", MemberRole::Manager, at)
    );
    let id = member.membership.unwrap();
    let membership = b.organizations_read.membership(&member, id).await.unwrap();
    assert_eq!(
        (membership.user_id, membership.organization_id),
        (ana.id, member.organization)
    );
    assert_eq!(
        b.organizations.organization_of(id).await.unwrap(),
        member.organization
    );
    assert_eq!(
        b.outbox.events_about(member.organization).await,
        [OrganizationEvent::REGISTERED]
    );

    let (twin, manager, events) = Organization::register(
        member.organization,
        UserId::generate(),
        "x@hub.test".into(),
        OrganizationName::new("Otra").unwrap(),
        at,
    );
    assert!(matches!(
        b.organizations.add(&twin, &manager, &events).await,
        Err(OrganizationError::AlreadyExists)
    ));
    assert_eq!(b.members_by_page(&member, 50).await.len(), 1);
}

async fn only_its_members_and_administrators_get_in(b: Backend) {
    let (ana, bea, admin) = (
        person(Role::Member),
        person(Role::Member),
        person(Role::Admin),
    );
    let member = b.register(&ana, "Club", t0()).await;
    let id = member.organization;
    assert!(matches!(
        b.organizations.member(id, &bea).await,
        Err(OrganizationError::NotFound)
    ));
    let as_admin = b.organizations.member(id, &admin).await.unwrap();
    assert!(as_admin.manages() && as_admin.membership.is_none());
    for actor in [bea, admin] {
        assert!(matches!(
            b.organizations
                .member(OrganizationId::generate(), &actor)
                .await,
            Err(OrganizationError::NotFound)
        ));
    }
    let joined = b.join(&member, &bea, MemberRole::Member).await;
    assert!(!joined.manages() && joined.membership.is_some());
}

async fn a_membership_is_only_reached_from_its_organization(b: Backend) {
    let (ana, bea) = (person(Role::Member), person(Role::Member));
    let (club, other) = (
        b.register(&ana, "Club", t0()).await,
        b.register(&bea, "Otra", t0()).await,
    );
    let id = club.membership.unwrap();
    assert!(matches!(
        b.organizations_read.membership(&other, id).await,
        Err(OrganizationError::MembershipNotFound)
    ));
    assert!(matches!(
        b.leave(&other, id).await,
        Err(OrganizationError::MembershipNotFound)
    ));
    let promote = b
        .organizations
        .update_membership(&other, id, Box::new(move |m, _| m.promote(&other, t0())))
        .await;
    assert!(matches!(
        promote,
        Err(OrganizationError::MembershipNotFound)
    ));
    assert_eq!(b.members_by_page(&club, 50).await.len(), 1);
}

async fn nobody_is_in_an_organization_twice(b: Backend) {
    let (ana, bea) = (person(Role::Member), person(Role::Member));
    let club = b.register(&ana, "Club", t0()).await;
    let beas = b.join(&club, &bea, MemberRole::Member).await;
    let again = b
        .try_join(
            &club,
            MembershipId::generate(),
            &bea,
            MemberRole::Manager,
            t0(),
        )
        .await;
    assert!(matches!(again, Err(OrganizationError::AlreadyMember)));
    let same_id = b
        .try_join(
            &club,
            beas.membership.unwrap(),
            &person(Role::Member),
            MemberRole::Member,
            t0(),
        )
        .await;
    assert!(matches!(
        same_id,
        Err(OrganizationError::MembershipAlreadyExists)
    ));
    assert_eq!(b.members_by_page(&club, 50).await.len(), 2);
}

async fn changes_are_saved_with_their_events(b: Backend) {
    let (ana, bea, at) = (person(Role::Member), person(Role::Member), t0());
    let club = b.register(&ana, "Club", at).await;
    let beas = b.join(&club, &bea, MemberRole::Member).await;
    let id = beas.membership.unwrap();
    let later = at + Duration::MINUTE;

    let name = OrganizationName::new("Club de montaña").unwrap();
    let saved = b
        .organizations
        .update(&club, Box::new(move |o| o.rename(&club, Some(name), later)))
        .await
        .unwrap();
    let read = b.organizations_read.organization(&club).await.unwrap();
    assert_eq!(OrganizationView::new(&saved, MemberRole::Manager), read);
    assert_eq!(
        (read.name.as_str(), read.updated_at),
        ("Club de montaña", later)
    );

    let saved = b
        .organizations
        .update_membership(&club, id, Box::new(move |m, _| m.promote(&club, later)))
        .await
        .unwrap();
    let read = b.organizations_read.membership(&club, id).await.unwrap();
    assert_eq!(MembershipView::from(&saved), read);
    assert_eq!(read.role, MemberRole::Manager);

    b.leave(&club, id).await.unwrap();
    assert!(matches!(
        b.organizations.member(club.organization, &bea).await,
        Err(OrganizationError::NotFound)
    ));
    assert_eq!(
        b.outbox.events_about(id).await,
        [
            OrganizationEvent::MEMBER_ADDED,
            OrganizationEvent::MEMBER_ROLE_CHANGED,
            OrganizationEvent::MEMBER_REMOVED
        ]
    );
    assert_eq!(
        b.outbox.events_about(club.organization).await[0..2],
        [
            OrganizationEvent::REGISTERED,
            OrganizationEvent::MEMBER_ADDED
        ]
    );
}

async fn the_lists_walk_by_pages_newest_first(b: Backend) {
    let (ana, bea, at) = (person(Role::Member), person(Role::Member), t0());
    let mut mine = Vec::new();
    for n in 0..5 {
        // Two or three share each moment.
        let when = at + Duration::microseconds(n / 3);
        mine.push((when, b.register(&ana, "Club", when).await.organization));
    }
    let theirs = b.register(&bea, "Otra", at).await;
    mine.sort_unstable_by(|a, b| b.cmp(a));
    let mine: Vec<_> = mine.into_iter().map(|(_, id)| id).collect();
    for limit in [1, 2, 5, 50] {
        let found = b.organizations_by_page(&ana, limit).await;
        assert!(
            found.iter().map(|o| o.id).eq(mine.iter().copied()),
            "{limit}"
        );
    }
    let all = b.organizations_by_page(&person(Role::Admin), 200).await;
    let of = |id| all.iter().find(|o| o.id == id).map(|o| o.role);
    assert_eq!(of(mine[0]), Some(MemberRole::Manager));
    assert_eq!(of(theirs.organization), Some(MemberRole::Manager));

    let club = b.organizations.member(mine[0], &ana).await.unwrap();
    let mut expected = vec![(
        b.members_by_page(&club, 50).await[0].created_at,
        club.membership.unwrap(),
    )];
    for n in 0..4 {
        let (id, when) = (MembershipId::generate(), at + Duration::seconds(1 + n / 2));
        b.try_join(&club, id, &person(Role::Member), MemberRole::Member, when)
            .await
            .unwrap();
        expected.push((when, id));
    }
    expected.sort_unstable_by(|a, b| b.cmp(a));
    let expected: Vec<_> = expected.into_iter().map(|(_, id)| id).collect();
    for limit in [1, 2, 5, 50] {
        let found = b.members_by_page(&club, limit).await;
        assert!(
            found.iter().map(|m| m.id).eq(expected.iter().copied()),
            "{limit}"
        );
    }

    let wanted = [expected[0], expected[3], MembershipId::generate()];
    let mut found: Vec<_> = b
        .organizations_read
        .memberships_by_id(&wanted)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    found.sort_unstable();
    let mut both = [expected[0], expected[3]];
    both.sort_unstable();
    assert_eq!(found, both);
    assert_eq!(
        b.organizations_read.memberships_by_id(&[]).await.unwrap(),
        []
    );
}

/// Every manager steps down at once: without the lock on the organization
/// each would see the others still there, and nobody would be left.
async fn somebody_always_manages(b: Backend) {
    let ana = person(Role::Member);
    let club = b.register(&ana, "Club", t0()).await;
    let mut managers = vec![club];
    for _ in 0..7 {
        let who = person(Role::Member);
        managers.push(b.join(&club, &who, MemberRole::Manager).await);
    }
    let b = Arc::new(b);
    let start = Arc::new(tokio::sync::Barrier::new(managers.len()));
    let mut tasks = tokio::task::JoinSet::new();
    for (n, who) in managers.into_iter().enumerate() {
        let (b, start) = (b.clone(), start.clone());
        tasks.spawn(async move {
            start.wait().await;
            let id = who.membership.unwrap();
            if n % 2 == 0 {
                return b.leave(&who, id).await;
            }
            let demote = Box::new(move |m: &mut Membership, others| m.demote(&who, others, t0()));
            let done = b.organizations.update_membership(&who, id, demote).await;
            done.map(drop)
        });
    }
    let results = tasks.join_all().await;
    let refused: Vec<_> = results.into_iter().filter_map(Result::err).collect();
    assert!(
        matches!(refused[..], [OrganizationError::LastManager]),
        "{refused:?}"
    );
    let left = b.members_by_page(&club, 50).await;
    let managers = left.iter().filter(|m| m.role == MemberRole::Manager);
    assert_eq!(managers.count(), 1);
}

macro_rules! contract_suite {
    ($backend:ident: $($case:ident),+ $(,)?) => {
        mod $backend {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $case() {
                    if let Some(backend) = super::$backend().await {
                        super::$case(backend).await;
                    }
                }
            )+
        }
    };
}

macro_rules! all_backends {
    ($($backend:ident),+) => {
        $(contract_suite!($backend:
            registering_stores_the_organization_and_its_manager,
            only_its_members_and_administrators_get_in,
            a_membership_is_only_reached_from_its_organization,
            nobody_is_in_an_organization_twice,
            changes_are_saved_with_their_events,
            the_lists_walk_by_pages_newest_first,
            somebody_always_manages,
        );)+
    };
}

all_backends!(memory);
// db:sqlite:begin
all_backends!(sqlite);
// db:sqlite:end
// db:postgres:begin
all_backends!(postgres);
// db:postgres:end
// db:libsql:begin
all_backends!(libsql);
// db:libsql:end
