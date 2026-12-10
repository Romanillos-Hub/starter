//! Where "now" comes from, so tests can control it.
use time::OffsetDateTime;

pub trait Clock: Send + Sync {
    /// UTC, truncated to whole microseconds: the precision every database
    /// backend stores, so a value reads back exactly as it was written.
    fn now(&self) -> OffsetDateTime;
}

/// The real clock, truncated to microseconds (what Postgres `timestamptz`
/// and the SQLite text format both keep).
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        truncate_to_micros(OffsetDateTime::now_utc())
    }
}

pub fn truncate_to_micros(t: OffsetDateTime) -> OffsetDateTime {
    t.replace_nanosecond(t.nanosecond() / 1_000 * 1_000)
        .expect("a smaller nanosecond value is always valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_clock_keeps_whole_microseconds() {
        assert_eq!(SystemClock.now().nanosecond() % 1_000, 0);
    }
}
