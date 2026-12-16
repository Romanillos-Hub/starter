//! A member's place in an activity.
use time::OffsetDateTime;

use super::{Activity, ActivityError, ActivityEvent, ActivityId, SignUpCancelled, SignedUp};
use crate::{
    UserId,
    organization::{Member, MembershipId, OrganizationId},
};

common::prefixed_id! {
    /// Chosen by the client.
    pub struct SignUpId("sgn");
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignUpState {
    Confirmed,
    Cancelled,
}

impl SignUpState {
    /// As stored and as the API writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl std::str::FromStr for SignUpState {
    type Err = ActivityError;

    fn from_str(name: &str) -> Result<Self, ActivityError> {
        match name {
            "confirmed" => Ok(Self::Confirmed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(ActivityError::infra(format!(
                "unknown sign-up state {name:?}"
            ))),
        }
    }
}

/// The fields are public to read: what protects it is that only `Activity`'s
/// repository takes one, and only these functions make and change it.
#[derive(Debug, Clone, PartialEq)]
pub struct SignUp {
    pub id: SignUpId,
    pub organization: OrganizationId,
    pub activity: ActivityId,
    pub participant: MembershipId,
    pub user: UserId,
    pub state: SignUpState,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl SignUp {
    /// Takes a place. An administrator from outside the organization manages
    /// it but has no membership to sign up with.
    pub fn request(
        id: SignUpId,
        by: &Member,
        activity: &mut Activity,
        now: OffsetDateTime,
    ) -> Result<(Self, Vec<ActivityEvent>), ActivityError> {
        activity.must_be_visible(by)?;
        let participant = by.membership.ok_or(ActivityError::MembersOnly)?;
        activity.take_place(now)?;
        let sign_up = Self {
            id,
            organization: by.organization,
            activity: activity.id(),
            participant,
            user: by.user,
            state: SignUpState::Confirmed,
            created_at: now,
            updated_at: now,
        };
        let event = ActivityEvent::SignedUp(SignedUp {
            sign_up_id: id,
            activity_id: activity.id(),
            user_id: by.user,
        });
        Ok((sign_up, vec![event]))
    }

    /// Whoever signed up and the managers see it; to others it does not exist.
    pub fn must_be_visible(&self, to: &Member) -> Result<(), ActivityError> {
        if self.organization == to.organization && (self.user == to.user || to.manages()) {
            Ok(())
        } else {
            Err(ActivityError::SignUpNotFound)
        }
    }

    /// Releases the place. Signing up again is a new sign-up.
    pub fn cancel(
        &mut self,
        by: &Member,
        activity: &mut Activity,
        now: OffsetDateTime,
    ) -> Result<Vec<ActivityEvent>, ActivityError> {
        self.must_be_visible(by)?;
        if self.state == SignUpState::Cancelled {
            return Err(ActivityError::SignUpCancelled);
        }
        self.state = SignUpState::Cancelled;
        self.updated_at = now;
        activity.release_place();
        Ok(vec![ActivityEvent::SignUpCancelled(SignUpCancelled {
            sign_up_id: self.id,
            activity_id: self.activity,
            cancelled_by: by.user,
        })])
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::{
        activity::{ActivityTitle, NewActivity, Places, Schedule},
        organization::MemberRole,
    };

    fn member(organization: OrganizationId, role: MemberRole) -> Member {
        Member {
            user: UserId::generate(),
            organization,
            role,
            membership: Some(MembershipId::generate()),
        }
    }

    #[test]
    fn places_are_taken_and_released() {
        let (org, now) = (OrganizationId::generate(), OffsetDateTime::now_utc());
        let ana = member(org, MemberRole::Manager);
        let [bea, carla] = [(); 2].map(|()| member(org, MemberRole::Member));
        let new = NewActivity {
            title: ActivityTitle::new("Taller").unwrap(),
            schedule: Schedule::new(now + Duration::DAY, None).unwrap(),
            places: Places::new(1).unwrap(),
            leader: None,
        };
        let (mut activity, _) = Activity::plan(ActivityId::generate(), &ana, new, now).unwrap();
        let mut request = |by: &Member, at| {
            SignUp::request(SignUpId::generate(), by, &mut activity, at).map(|(made, _)| made)
        };

        // A draft: nothing to see for a member, not open yet for a manager.
        assert!(matches!(request(&bea, now), Err(ActivityError::NotFound)));
        assert!(matches!(request(&ana, now), Err(ActivityError::Closed)));
        activity.publish(&ana, now).unwrap();
        let mut request = |by: &Member, at| {
            SignUp::request(SignUpId::generate(), by, &mut activity, at).map(|(made, _)| made)
        };
        let outsider = Member {
            membership: None,
            ..ana
        };
        assert!(matches!(
            request(&outsider, now),
            Err(ActivityError::MembersOnly)
        ));
        let late = now + 2 * Duration::DAY;
        assert!(matches!(request(&bea, late), Err(ActivityError::Closed)));
        let mut beas = request(&bea, now).unwrap();
        assert!(matches!(request(&carla, now), Err(ActivityError::Full)));

        assert!(matches!(
            beas.cancel(&carla, &mut activity, now),
            Err(ActivityError::SignUpNotFound)
        ));
        beas.cancel(&ana, &mut activity, now).unwrap();
        assert_eq!(
            (beas.state, activity.places_taken()),
            (SignUpState::Cancelled, 0)
        );
        assert!(matches!(
            beas.cancel(&bea, &mut activity, now),
            Err(ActivityError::SignUpCancelled)
        ));
    }
}
