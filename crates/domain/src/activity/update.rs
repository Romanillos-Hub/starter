//! How an `Activity` changes: edited, published, cancelled, and its places
//! taken and released by sign-ups.
use time::OffsetDateTime;

use super::{
    Activity, ActivityCancelled, ActivityEdited, ActivityError, ActivityEvent, ActivityPublished,
    ActivityState, ActivityTitle, CancellationReason, Places, Schedule,
};
use crate::organization::{Member, MembershipId};

/// What an edit changes; `None` stays as it is. For what can be empty there
/// is a second `Option`: `Some(None)` empties it.
#[derive(Debug, Clone, Default)]
pub struct ActivityChanges {
    pub title: Option<ActivityTitle>,
    pub starts_at: Option<OffsetDateTime>,
    pub ends_at: Option<Option<OffsetDateTime>>,
    pub places: Option<Places>,
    pub leader: Option<Option<MembershipId>>,
}

impl Activity {
    /// The rules are checked on the result, not on what was sent: an end
    /// that was fine can be wrong once the start moves.
    pub fn edit(
        &mut self,
        by: &Member,
        changes: ActivityChanges,
        now: OffsetDateTime,
    ) -> Result<Vec<ActivityEvent>, ActivityError> {
        by.must_manage()?;
        self.must_not_be_cancelled()?;
        let mut edited = self.clone();
        edited.title = changes.title.unwrap_or(edited.title);
        edited.schedule = Schedule::new(
            changes.starts_at.unwrap_or(self.schedule.starts_at()),
            changes.ends_at.unwrap_or(self.schedule.ends_at()),
        )?;
        edited.places = changes.places.unwrap_or(edited.places);
        if edited.places.get() < self.places_taken {
            return Err(ActivityError::PlacesTaken(self.places_taken));
        }
        edited.leader = changes.leader.unwrap_or(edited.leader);
        if edited == *self {
            return Ok(Vec::new());
        }
        edited.updated_at = now;
        *self = edited;
        Ok(vec![ActivityEvent::Edited(ActivityEdited {
            activity_id: self.id,
            edited_by: by.user,
        })])
    }

    pub fn publish(
        &mut self,
        by: &Member,
        now: OffsetDateTime,
    ) -> Result<Vec<ActivityEvent>, ActivityError> {
        by.must_manage()?;
        if self.state != ActivityState::Draft {
            return Err(ActivityError::NotDraft);
        }
        if self.schedule.starts_at() <= now {
            return Err(ActivityError::Started);
        }
        self.state = ActivityState::Published;
        self.updated_at = now;
        Ok(vec![ActivityEvent::Published(ActivityPublished {
            activity_id: self.id,
            organization_id: self.organization,
            published_by: by.user,
        })])
    }

    /// Whoever signed up keeps seeing it, with the reason.
    pub fn cancel(
        &mut self,
        by: &Member,
        reason: CancellationReason,
        now: OffsetDateTime,
    ) -> Result<Vec<ActivityEvent>, ActivityError> {
        by.must_manage()?;
        self.must_not_be_cancelled()?;
        self.state = ActivityState::Cancelled;
        self.cancellation_reason = Some(reason);
        self.updated_at = now;
        Ok(vec![ActivityEvent::Cancelled(ActivityCancelled {
            activity_id: self.id,
            organization_id: self.organization,
            cancelled_by: by.user,
        })])
    }

    fn must_not_be_cancelled(&self) -> Result<(), ActivityError> {
        if self.state == ActivityState::Cancelled {
            Err(ActivityError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Only a `SignUp` takes and releases places. It is not an edit of the
    /// activity, so `updated_at` stays.
    pub(super) fn take_place(&mut self, now: OffsetDateTime) -> Result<(), ActivityError> {
        if self.state != ActivityState::Published || self.schedule.starts_at() <= now {
            return Err(ActivityError::Closed);
        }
        if self.places_taken >= self.places.get() {
            return Err(ActivityError::Full);
        }
        self.places_taken += 1;
        Ok(())
    }

    pub(super) fn release_place(&mut self) {
        self.places_taken = self.places_taken.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::{
        UserId,
        activity::{ActivityId, NewActivity},
        organization::{MemberRole, OrganizationId},
    };

    fn person(role: MemberRole) -> Member {
        Member {
            user: UserId::generate(),
            organization: OrganizationId::generate(),
            role,
            membership: Some(MembershipId::generate()),
        }
    }

    fn planned(by: &Member, now: OffsetDateTime) -> Activity {
        let new = NewActivity {
            title: ActivityTitle::new("Ruta").unwrap(),
            schedule: Schedule::new(now + Duration::DAY, Some(now + 2 * Duration::DAY)).unwrap(),
            places: Places::new(2).unwrap(),
            leader: by.membership,
        };
        Activity::plan(ActivityId::generate(), by, new, now)
            .unwrap()
            .0
    }

    #[test]
    fn an_edit_keeps_what_it_does_not_mention_and_can_empty_the_rest() {
        let now = truncated();
        let ana = person(MemberRole::Manager);
        let mut activity = planned(&ana, now);
        let before = activity.clone();
        assert_eq!(
            activity
                .edit(&ana, ActivityChanges::default(), now + Duration::HOUR)
                .unwrap(),
            vec![]
        );
        assert_eq!(activity, before);
        let changes = ActivityChanges {
            ends_at: Some(None),
            leader: Some(None),
            ..Default::default()
        };
        assert_eq!(activity.edit(&ana, changes, now).unwrap().len(), 1);
        assert_eq!(
            (activity.schedule().ends_at(), activity.leader()),
            (None, None)
        );
        assert_eq!(activity.title(), before.title());
    }

    fn truncated() -> OffsetDateTime {
        common::clock::truncate_to_micros(OffsetDateTime::now_utc())
    }

    #[test]
    fn an_edit_is_judged_by_its_result() {
        let now = truncated();
        let ana = person(MemberRole::Manager);
        let mut activity = planned(&ana, now);
        // The end is not mentioned, and it is now before the start.
        let late = ActivityChanges {
            starts_at: Some(now + 3 * Duration::DAY),
            ..Default::default()
        };
        assert!(matches!(
            activity.edit(&ana, late, now),
            Err(ActivityError::EndsBeforeStart)
        ));
        activity.publish(&ana, now).unwrap();
        activity.take_place(now).unwrap();
        activity.take_place(now).unwrap();
        let fewer = ActivityChanges {
            places: Some(Places::new(1).unwrap()),
            ..Default::default()
        };
        assert!(matches!(
            activity.edit(&ana, fewer, now),
            Err(ActivityError::PlacesTaken(2))
        ));
    }

    #[test]
    fn it_goes_from_draft_to_published_to_cancelled_and_never_back() {
        let now = truncated();
        let ana = person(MemberRole::Manager);
        let reason = || CancellationReason::new("Alerta por viento").unwrap();
        let mut activity = planned(&ana, now);
        assert!(matches!(
            activity.publish(&ana, now + 9 * Duration::DAY),
            Err(ActivityError::Started)
        ));
        activity.publish(&ana, now).unwrap();
        assert!(matches!(
            activity.publish(&ana, now),
            Err(ActivityError::NotDraft)
        ));
        activity.cancel(&ana, reason(), now).unwrap();
        assert_eq!(activity.cancellation_reason(), Some(&reason()));
        for refused in [
            activity.cancel(&ana, reason(), now),
            activity.edit(&ana, ActivityChanges::default(), now),
        ] {
            assert!(matches!(refused, Err(ActivityError::Cancelled)));
        }
    }

    #[test]
    fn a_member_who_does_not_manage_changes_nothing() {
        let now = truncated();
        let mut activity = planned(&person(MemberRole::Manager), now);
        let bea = person(MemberRole::Member);
        let reason = CancellationReason::new("No").unwrap();
        for refused in [
            activity.edit(&bea, ActivityChanges::default(), now),
            activity.publish(&bea, now),
            activity.cancel(&bea, reason, now),
        ] {
            assert!(matches!(refused, Err(ActivityError::ManagersOnly)));
        }
    }
}
