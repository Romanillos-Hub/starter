use common::clock::truncate_to_micros;
use time::{OffsetDateTime, UtcOffset};

use super::ActivityError;

/// When an activity starts and, if it is known, when it ends. Moments in
/// UTC, to the microsecond, which is what every store keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    starts_at: OffsetDateTime,
    ends_at: Option<OffsetDateTime>,
}

impl Schedule {
    pub fn new(
        starts_at: OffsetDateTime,
        ends_at: Option<OffsetDateTime>,
    ) -> Result<Self, ActivityError> {
        if ends_at.is_some_and(|end| end <= starts_at) {
            return Err(ActivityError::EndsBeforeStart);
        }
        let stored = |at| truncate_to_micros(OffsetDateTime::to_offset(at, UtcOffset::UTC));
        Ok(Self {
            starts_at: stored(starts_at),
            ends_at: ends_at.map(stored),
        })
    }

    /// A moment a client wrote. One centuries away is a mistake, and the
    /// first and last years of the calendar do not survive a change of zone.
    pub fn moment(at: OffsetDateTime) -> Result<OffsetDateTime, ActivityError> {
        if (1900..=2200).contains(&at.year()) {
            Ok(at)
        } else {
            Err(ActivityError::DateInvalid)
        }
    }

    pub fn starts_at(self) -> OffsetDateTime {
        self.starts_at
    }
    pub fn ends_at(self) -> Option<OffsetDateTime> {
        self.ends_at
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    // scenario: activities / Una actividad no puede acabar antes de empezar
    #[test]
    fn it_ends_after_it_starts_or_nobody_knows_when() {
        let start = datetime!(2027-03-01 10:00 +1);
        assert_eq!(
            Schedule::new(start, None).unwrap().starts_at(),
            datetime!(2027-03-01 09:00 UTC)
        );
        assert!(Schedule::new(start, Some(datetime!(2027-03-01 12:00 +1))).is_ok());
        for end in [
            start,
            datetime!(2027-03-01 09:30 UTC) - time::Duration::HOUR,
        ] {
            assert!(matches!(
                Schedule::new(start, Some(end)),
                Err(ActivityError::EndsBeforeStart)
            ));
        }
        assert!(Schedule::moment(start).is_ok());
        assert!(Schedule::moment(datetime!(9999-12-31 23:59 -1)).is_err());
    }
}
