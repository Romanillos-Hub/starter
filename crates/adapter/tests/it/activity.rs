//! The contract suite of activities and sign-ups, over the backends of
//! `organization.rs`.
use std::sync::Arc;

use app::{
    io::{ActivityView, SignUpView},
    query::ActivitySort,
};
use common::paginate::{PageRequest, Sort, SortedRequest};
use domain::{
    Actor, Role,
    activity::{
        Activity, ActivityChanges, ActivityError, ActivityEvent, ActivityId, ActivityState,
        ActivityTitle, CancellationReason, NewActivity, Places, Schedule, SignUp, SignUpId,
        SignUpState,
    },
    organization::{Member, MemberRole},
};
use time::{Duration, OffsetDateTime};

use crate::organization::{Backend, person, t0};

// --- Helpers -----------------------------------------------------------------

fn new_activity(title: &str, starts_at: OffsetDateTime, places: u32) -> NewActivity {
    NewActivity {
        title: ActivityTitle::new(title).unwrap(),
        schedule: Schedule::new(starts_at, Some(starts_at + Duration::HOUR)).unwrap(),
        places: Places::new(places).unwrap(),
        leader: None,
    }
}

impl Backend {
    async fn plan(&self, by: &Member, new: NewActivity) -> Activity {
        let (activity, events) = Activity::plan(ActivityId::generate(), by, new, t0()).unwrap();
        self.activities.add(&activity, &events).await.unwrap();
        activity
    }

    async fn published(
        &self,
        by: &Member,
        title: &str,
        at: OffsetDateTime,
        places: u32,
    ) -> Activity {
        let id = self.plan(by, new_activity(title, at, places)).await.id();
        let by = *by;
        let publish = Box::new(move |a: &mut Activity| a.publish(&by, t0()));
        self.activities.update(&by, id, publish).await.unwrap()
    }

    async fn edit(
        &self,
        by: &Member,
        id: ActivityId,
        changes: ActivityChanges,
    ) -> Result<Activity, ActivityError> {
        let by = *by;
        let edit = Box::new(move |a: &mut Activity| a.edit(&by, changes, t0()));
        self.activities.update(&by, id, edit).await
    }

    async fn sign_up(&self, by: &Member, to: ActivityId) -> Result<SignUp, ActivityError> {
        let by = *by;
        let request =
            Box::new(move |a: &mut Activity| SignUp::request(SignUpId::generate(), &by, a, t0()));
        self.activities.sign_up(&by, to, request).await
    }

    async fn cancel_sign_up(&self, by: &Member, id: SignUpId) -> Result<SignUp, ActivityError> {
        let by = *by;
        let cancel = Box::new(move |s: &mut SignUp, a: &mut Activity| s.cancel(&by, a, t0()));
        self.activities.update_sign_up(&by, id, cancel).await
    }

    async fn cancel(&self, by: &Member, id: ActivityId) -> Activity {
        let (by, reason) = (*by, CancellationReason::new("Llueve").unwrap());
        let cancel = Box::new(move |a: &mut Activity| a.cancel(&by, reason, t0()));
        self.activities.update(&by, id, cancel).await.unwrap()
    }

    /// The whole list, `limit` at a time, each cursor through its text.
    async fn by_page(
        &self,
        member: &Member,
        state: Option<ActivityState>,
        sort: &str,
        limit: u32,
    ) -> Vec<ActivityId> {
        let sort: Sort<ActivitySort> = sort.parse().unwrap();
        let (mut found, mut after) = (Vec::new(), None);
        loop {
            let request = SortedRequest::new(Some(limit), sort, after).unwrap();
            let page = self.activities_read.activities(member, state, &request);
            let page = page.await.unwrap();
            found.extend(page.items.iter().map(|a| a.id));
            let Some(next) = page.next else { return found };
            after = Some(next.to_string().parse().unwrap());
        }
    }

    async fn own_sign_ups(&self, actor: &Actor, limit: u32) -> Vec<SignUpId> {
        let (mut found, mut after) = (Vec::new(), None);
        loop {
            let request = PageRequest::new(Some(limit), after);
            let page = self.activities_read.sign_ups_of(actor, request);
            let page = page.await.unwrap();
            found.extend(page.items.iter().map(|s| s.id));
            let Some(next) = page.next else { return found };
            after = Some(next.to_string().parse().unwrap());
        }
    }
}

/// An organization with a manager and a member.
async fn club(b: &Backend) -> (Member, Member, Actor) {
    let (ana, bea) = (person(Role::Member), person(Role::Member));
    let manager = b.register(&ana, "Club", t0()).await;
    let member = b.join(&manager, &bea, MemberRole::Member).await;
    (manager, member, bea)
}

fn tomorrow() -> OffsetDateTime {
    t0() + Duration::DAY
}

// --- Cases -------------------------------------------------------------------

async fn planning_and_editing_keep_every_field(b: Backend) {
    let (ana, bea, _) = club(&b).await;
    let mut new = new_activity("Excursión a la laguna", tomorrow(), 12);
    new.leader = bea.membership;
    let planned = b.plan(&ana, new).await;
    let id = planned.id();
    let read = b.activities_read.activity(&ana, id).await.unwrap();
    assert_eq!(read, ActivityView::from(&planned));
    assert_eq!(read.leader_id, bea.membership);
    assert_eq!(
        b.activities.organization_of(id).await.unwrap(),
        ana.organization
    );
    assert!(matches!(
        b.activities.add(&planned, &[]).await,
        Err(ActivityError::AlreadyExists)
    ));

    let emptied = ActivityChanges {
        ends_at: Some(None),
        leader: Some(None),
        ..ActivityChanges::default()
    };
    let saved = b.edit(&ana, id, emptied).await.unwrap();
    let read = b.activities_read.activity(&ana, id).await.unwrap();
    assert_eq!(read, ActivityView::from(&saved));
    assert_eq!((read.ends_at, read.leader_id), (None, None));
    assert_eq!(read.title, "Excursión a la laguna");

    let cancelled = b.cancel(&ana, id).await;
    let read = b.activities_read.activity(&ana, id).await.unwrap();
    assert_eq!(read, ActivityView::from(&cancelled));
    assert_eq!(read.cancellation_reason.as_deref(), Some("Llueve"));
    assert_eq!(
        b.outbox.events_about(id).await,
        [
            ActivityEvent::PLANNED,
            ActivityEvent::EDITED,
            ActivityEvent::CANCELLED
        ]
    );
}

async fn a_refused_change_leaves_nothing_behind(b: Backend) {
    let (ana, bea, _) = club(&b).await;
    let activity = b.published(&ana, "Taller", tomorrow(), 3).await;
    b.sign_up(&bea, activity.id()).await.unwrap();
    b.sign_up(&ana, activity.id()).await.unwrap();
    let fewer = ActivityChanges {
        places: Some(Places::new(1).unwrap()),
        ..ActivityChanges::default()
    };
    assert!(matches!(
        b.edit(&ana, activity.id(), fewer).await,
        Err(ActivityError::PlacesTaken(2))
    ));
    let read = b.activities_read.activity(&ana, activity.id()).await;
    assert_eq!(read.unwrap().places, 3);
    let events = b.outbox.events_about(activity.id()).await;
    assert!(!events.iter().any(|name| name == ActivityEvent::EDITED));
}

async fn nothing_crosses_from_one_organization_to_another(b: Backend) {
    let (ana, bea, _) = club(&b).await;
    let (other, ..) = club(&b).await;
    let activity = b.published(&ana, "Taller", tomorrow(), 3).await;
    let sign_up = b.sign_up(&bea, activity.id()).await.unwrap();
    assert!(matches!(
        b.activities_read.activity(&other, activity.id()).await,
        Err(ActivityError::NotFound)
    ));
    assert!(matches!(
        b.edit(&other, activity.id(), ActivityChanges::default())
            .await,
        Err(ActivityError::NotFound)
    ));
    assert!(matches!(
        b.sign_up(&other, activity.id()).await,
        Err(ActivityError::NotFound)
    ));
    assert!(matches!(
        b.activities_read.sign_up(&other, sign_up.id).await,
        Err(ActivityError::SignUpNotFound)
    ));
    assert!(matches!(
        b.cancel_sign_up(&other, sign_up.id).await,
        Err(ActivityError::SignUpNotFound)
    ));
    assert_eq!(b.by_page(&other, None, "startsAt", 50).await, []);
    let all = PageRequest::new(None, None);
    let theirs = b.activities_read.sign_ups_for(&other, activity.id(), all);
    assert_eq!(theirs.await.unwrap().items, []);
}

async fn drafts_are_only_for_managers(b: Backend) {
    let (ana, bea, _) = club(&b).await;
    let draft = b.plan(&ana, new_activity("Borrador", tomorrow(), 3)).await;
    let open = b.published(&ana, "Abierta", tomorrow(), 3).await;
    assert!(matches!(
        b.activities_read.activity(&bea, draft.id()).await,
        Err(ActivityError::NotFound)
    ));
    assert!(matches!(
        b.sign_up(&bea, draft.id()).await,
        Err(ActivityError::NotFound)
    ));
    assert_eq!(b.by_page(&bea, None, "startsAt", 50).await, [open.id()]);
    let drafts = Some(ActivityState::Draft);
    assert_eq!(b.by_page(&ana, drafts, "startsAt", 50).await, [draft.id()]);
    assert_eq!(b.by_page(&bea, drafts, "startsAt", 50).await, []);
}

/// Both orders, both ways, with rows that tie: the text order is the same on
/// every database, and no row is skipped or repeated at the seams.
async fn the_list_is_walked_in_the_order_asked_for(b: Backend) {
    let (ana, ..) = club(&b).await;
    let at = tomorrow();
    let mut made = Vec::new();
    for (title, hours) in [
        ("Óperas", 3),
        ("zumba", 1),
        ("Ajedrez", 2),
        ("ábaco", 2),
        ("Ñoquis", 1),
        ("Nadar", 5),
        ("ajedrez", 2),
    ] {
        let starts = at + Duration::hours(hours);
        made.push((
            title,
            starts,
            b.published(&ana, title, starts, 3).await.id(),
        ));
    }
    let folded = |title: &str| common::paginate::sort_text(title);
    let mut by_title = made.clone();
    by_title.sort_by_key(|(title, _, id)| (folded(title), *id));
    let mut by_start = made.clone();
    by_start.sort_by_key(|(_, starts, id)| (*starts, *id));
    assert_eq!(by_title[0].0, "ábaco");
    assert_eq!(by_title[6].0, "zumba");

    for (sort, expected) in [("title", by_title), ("startsAt", by_start)] {
        let mut expected: Vec<_> = expected.into_iter().map(|(_, _, id)| id).collect();
        for limit in [1, 2, 3, 7, 50] {
            assert_eq!(
                b.by_page(&ana, None, sort, limit).await,
                expected,
                "{sort} {limit}"
            );
        }
        expected.reverse();
        let sort = format!("-{sort}");
        for limit in [1, 3, 50] {
            assert_eq!(
                b.by_page(&ana, None, &sort, limit).await,
                expected,
                "{sort} {limit}"
            );
        }
    }
    b.cancel(&ana, made[0].2).await;
    let cancelled = Some(ActivityState::Cancelled);
    assert_eq!(b.by_page(&ana, cancelled, "title", 2).await, [made[0].2]);
    let open = b
        .by_page(&ana, Some(ActivityState::Published), "title", 2)
        .await;
    assert_eq!(open.len(), 6);
}

async fn a_place_is_taken_and_released(b: Backend) {
    let (ana, bea, beas_actor) = club(&b).await;
    let activity = b.published(&ana, "Taller", tomorrow(), 1).await;
    let first = b.sign_up(&bea, activity.id()).await.unwrap();
    let taken = async || {
        let read = b.activities_read.activity(&ana, activity.id()).await;
        read.unwrap().places_taken
    };
    assert_eq!(taken().await, 1);
    let read = b.activities_read.sign_up(&bea, first.id).await.unwrap();
    assert_eq!(read, SignUpView::from(&first));
    assert!(matches!(
        b.sign_up(&ana, activity.id()).await,
        Err(ActivityError::Full)
    ));

    let saved = b.cancel_sign_up(&bea, first.id).await.unwrap();
    assert_eq!(saved.state, SignUpState::Cancelled);
    assert_eq!(taken().await, 0);
    assert!(matches!(
        b.cancel_sign_up(&bea, first.id).await,
        Err(ActivityError::SignUpCancelled)
    ));
    assert_eq!(taken().await, 0, "the place is not released twice");

    // Again is a new one; the cancelled one stays in the list.
    let second = b.sign_up(&bea, activity.id()).await.unwrap();
    let mine = b.own_sign_ups(&beas_actor, 1).await;
    assert_eq!(mine.len(), 2);
    assert!(mine.contains(&first.id) && mine.contains(&second.id));
    assert_eq!(
        b.outbox.events_about(first.id).await,
        [ActivityEvent::SIGNED_UP, ActivityEvent::SIGN_UP_CANCELLED]
    );
}

async fn sign_ups_are_seen_by_their_person_and_the_managers(b: Backend) {
    let (ana, bea, beas_actor) = club(&b).await;
    let carla = b
        .join(&ana, &person(Role::Member), MemberRole::Member)
        .await;
    let activity = b.published(&ana, "Taller", tomorrow(), 5).await;
    let beas = b.sign_up(&bea, activity.id()).await.unwrap();
    b.sign_up(&carla, activity.id()).await.unwrap();
    for (who, count) in [(ana, 2), (bea, 1), (carla, 1)] {
        let all = PageRequest::new(None, None);
        let seen = b.activities_read.sign_ups_for(&who, activity.id(), all);
        assert_eq!(seen.await.unwrap().items.len(), count);
    }
    assert!(matches!(
        b.activities_read.sign_up(&carla, beas.id).await,
        Err(ActivityError::SignUpNotFound)
    ));
    assert_eq!(b.own_sign_ups(&beas_actor, 50).await, [beas.id]);

    // Out of the organization, out of its sign-ups.
    b.leave(&bea, bea.membership.unwrap()).await.unwrap();
    assert_eq!(b.own_sign_ups(&beas_actor, 50).await, []);

    let wanted = [activity.id(), ActivityId::generate()];
    let found = b.activities_read.activities_by_id(&wanted).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(b.activities_read.activities_by_id(&[]).await.unwrap(), []);
}

async fn what_someone_holds_is_what_is_still_to_come(b: Backend) {
    let (ana, bea, _) = club(&b).await;
    let mut led = new_activity("Dirige Bea", tomorrow(), 5);
    led.leader = bea.membership;
    let led = b.plan(&ana, led).await;
    let soon = b.published(&ana, "Mañana", tomorrow(), 5).await;
    let later = b
        .published(&ana, "Otro día", tomorrow() + Duration::DAY, 5)
        .await;
    b.sign_up(&bea, soon.id()).await.unwrap();
    let kept = b.sign_up(&bea, later.id()).await.unwrap();
    let cancelled = b.sign_up(&bea, b.published(&ana, "No", tomorrow(), 2).await.id());
    let cancelled = cancelled.await.unwrap();
    b.cancel_sign_up(&bea, cancelled.id).await.unwrap();

    let after_soon = tomorrow() + Duration::HOUR;
    let held = b.activities.held_by(bea.membership.unwrap(), after_soon);
    let held = held.await.unwrap();
    assert_eq!((held.leads, held.sign_ups), (vec![led.id()], vec![kept.id]));
    let nothing = b.activities.held_by(ana.membership.unwrap(), t0()).await;
    let nothing = nothing.unwrap();
    assert!(nothing.leads.is_empty() && nothing.sign_ups.is_empty());
}

/// Ten people want three places at the same moment.
// scenario: activities / La última plaza no se ocupa dos veces
async fn the_last_place_is_never_taken_twice(b: Backend) {
    let (ana, ..) = club(&b).await;
    let activity = b.published(&ana, "Taller", tomorrow(), 3).await.id();
    let mut people = Vec::new();
    for _ in 0..10 {
        people.push(
            b.join(&ana, &person(Role::Member), MemberRole::Member)
                .await,
        );
    }
    let b = Arc::new(b);
    let start = Arc::new(tokio::sync::Barrier::new(people.len()));
    let mut tasks = tokio::task::JoinSet::new();
    for who in people {
        let (b, start) = (b.clone(), start.clone());
        tasks.spawn(async move {
            start.wait().await;
            b.sign_up(&who, activity).await
        });
    }
    let (made, refused): (Vec<_>, Vec<_>) =
        tasks.join_all().await.into_iter().partition(Result::is_ok);
    assert_eq!(made.len(), 3);
    for refusal in refused {
        assert!(matches!(refusal, Err(ActivityError::Full)), "{refusal:?}");
    }
    let read = b.activities_read.activity(&ana, activity).await.unwrap();
    assert_eq!(read.places_taken, 3);
}

/// The same person, from two tabs.
async fn nobody_signs_up_twice_even_at_once(b: Backend) {
    let (ana, bea, _) = club(&b).await;
    let activity = b.published(&ana, "Taller", tomorrow(), 9).await.id();
    let b = Arc::new(b);
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let b = b.clone();
        tasks.spawn(async move { b.sign_up(&bea, activity).await });
    }
    let (made, refused): (Vec<_>, Vec<_>) =
        tasks.join_all().await.into_iter().partition(Result::is_ok);
    assert_eq!(made.len(), 1);
    for refusal in refused {
        assert!(
            matches!(refusal, Err(ActivityError::AlreadySignedUp)),
            "{refusal:?}"
        );
    }
    let read = b.activities_read.activity(&ana, activity).await.unwrap();
    assert_eq!(read.places_taken, 1, "a refused one takes no place");
}

macro_rules! contract_suite {
    ($backend:ident: $($case:ident),+ $(,)?) => {
        mod $backend {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $case() {
                    if let Some(backend) = crate::organization::$backend().await {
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
            planning_and_editing_keep_every_field,
            a_refused_change_leaves_nothing_behind,
            nothing_crosses_from_one_organization_to_another,
            drafts_are_only_for_managers,
            the_list_is_walked_in_the_order_asked_for,
            a_place_is_taken_and_released,
            sign_ups_are_seen_by_their_person_and_the_managers,
            what_someone_holds_is_what_is_still_to_come,
            the_last_place_is_never_taken_twice,
            nobody_signs_up_twice_even_at_once,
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
