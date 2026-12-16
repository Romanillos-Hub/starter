//! Lists a page at a time, by position (keyset pagination): the caller says
//! where the last page ended and the store reads on from there, so a page
//! costs the same wherever it is and a row written meanwhile shifts nothing.
//!
//! A list is ordered newest first by a time and, for equal times, by id;
//! `sorted` is for the ones whose order the client chooses.
//! The limit is clamped here, once, so no adapter has to trust a number that
//! came from a query string.
//!
//! A row whose time changes while someone is paging moves to the top. If it
//! had been shown it is not shown again; if it had not, the pages still to
//! come skip it, and it appears when the list is read from the start.
mod sorted;

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, macros::datetime};
use uuid::Uuid;

pub use self::sorted::{Sort, SortField, SortKey, SortedCursor, SortedRequest, sort_text};
use crate::prefixed_id::{LEN, from_short, to_short};

/// A position in a list: the time and id of the last row read. It is a
/// place, not a row, so it stays good when that row is changed or deleted.
///
/// Its text form (`Display`, `FromStr`, serde) is what the API calls
/// `cursor`: the time in nanoseconds and the id, each as 22 letters and
/// digits. Clients must treat it as opaque. It says only what the last item
/// of the page already showed, and it grants nothing: the list's own access
/// filter applies to whoever sends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Cursor {
    /// Exactly what the store orders by: a rounded time skips or repeats rows.
    pub at: OffsetDateTime,
    pub id: Uuid,
}

/// Before every row, so the first page is the same query as the others.
const START: Cursor = Cursor {
    at: datetime!(9999-12-31 23:59:59.999999 UTC),
    id: Uuid::max(),
};

/// The text is not a cursor this server wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("malformed cursor")]
pub struct ParseCursorError;

impl fmt::Display for Cursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let nanos = self.at.unix_timestamp_nanos().cast_unsigned();
        write!(f, "{}{}", to_short(nanos), to_short(self.id.as_u128()))
    }
}

impl FromStr for Cursor {
    type Err = ParseCursorError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (at, id) = text.split_at_checked(LEN).ok_or(ParseCursorError)?;
        let nanos = from_short(at).ok_or(ParseCursorError)?.cast_signed();
        let id = from_short(id).ok_or(ParseCursorError)?;
        OffsetDateTime::from_unix_timestamp_nanos(nanos)
            .ok()
            // What every store can hold, and four digits sort as text.
            .filter(|at| (0..=9999).contains(&at.year()))
            .map(|at| Self {
                at,
                id: Uuid::from_u128(id),
            })
            .ok_or(ParseCursorError)
    }
}

impl TryFrom<String> for Cursor {
    type Error = ParseCursorError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Cursor> for String {
    fn from(cursor: Cursor) -> Self {
        cursor.to_string()
    }
}

/// What a caller asks for: at most `limit` items, the ones that follow `after`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    limit: u32,
    after: Cursor,
}

impl PageRequest {
    pub const DEFAULT_LIMIT: u32 = 50;
    pub const MAX_LIMIT: u32 = 200;

    /// `None` means the default limit and the start of the list; a limit
    /// above `MAX_LIMIT` is clamped and 0 becomes 1.
    pub fn new(limit: Option<u32>, after: Option<Cursor>) -> Self {
        Self {
            limit: limit
                .unwrap_or(Self::DEFAULT_LIMIT)
                .clamp(1, Self::MAX_LIMIT),
            after: after.unwrap_or(START),
        }
    }

    pub fn limit(self) -> u32 {
        self.limit
    }

    /// The store answers the rows whose (time, id) is less than this one.
    pub fn after(self) -> Cursor {
        self.after
    }

    /// Ask the store for one item more than the page holds: if it arrives,
    /// there is a next page.
    pub fn fetch(self) -> u32 {
        self.limit + 1
    }
}

impl Default for PageRequest {
    fn default() -> Self {
        Self::new(None, None)
    }
}

/// One page of results, and where the next one starts if there is more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T, C = Cursor> {
    pub items: Vec<T>,
    pub next: Option<C>,
}

impl<T> Page<T> {
    /// From what the store returned for `request.fetch()` items; `position`
    /// says where an item is in the list.
    pub fn from_fetched(
        request: PageRequest,
        mut fetched: Vec<T>,
        position: impl FnOnce(&T) -> Cursor,
    ) -> Self {
        let limit = request.limit as usize;
        let more = fetched.len() > limit;
        fetched.truncate(limit);
        Self {
            next: fetched.last().filter(|_| more).map(position),
            items: fetched,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor(at: OffsetDateTime) -> Cursor {
        Cursor {
            at,
            id: Uuid::now_v7(),
        }
    }

    #[test]
    fn the_limit_is_clamped() {
        assert_eq!(PageRequest::new(None, None).limit(), 50);
        assert_eq!(PageRequest::new(Some(0), None).limit(), 1);
        assert_eq!(PageRequest::new(Some(10_000), None).limit(), 200);
    }

    #[test]
    fn an_extra_item_means_a_next_page_after_the_last_one_kept() {
        let request = PageRequest::new(Some(2), None);
        let [a, b, c] =
            [3, 2, 1].map(|second| cursor(OffsetDateTime::from_unix_timestamp(second).unwrap()));
        let page = Page::from_fetched(request, vec![a, b, c], |item| *item);
        assert_eq!((page.items, page.next), (vec![a, b], Some(b)));
        let last = Page::from_fetched(request, vec![a, b], |item| *item);
        assert_eq!((last.items, last.next), (vec![a, b], None));
        assert_eq!(Page::from_fetched(request, vec![], |item| *item).next, None);
    }

    #[test]
    fn a_cursor_survives_its_text_form_to_the_nanosecond() {
        for at in [
            datetime!(2026-12-15 10:00:00.123456789 UTC),
            datetime!(2026-12-15 10:00:00 UTC),
            datetime!(1969-07-20 20:17:40.000001 UTC),
        ] {
            let cursor = cursor(at);
            let text = cursor.to_string();
            assert_eq!(text.parse(), Ok(cursor));
            assert!(text.bytes().all(|b| b.is_ascii_alphanumeric()), "{text}");
            assert!(!text.contains(&cursor.id.simple().to_string()));
            assert_eq!(serde_json::to_value(cursor).unwrap(), text);
            assert_eq!(
                serde_json::from_value::<Cursor>(text.into()).unwrap(),
                cursor
            );
        }
        assert_eq!(START.to_string().parse(), Ok(START));
    }

    #[test]
    fn anything_else_is_not_a_cursor() {
        let good = cursor(OffsetDateTime::UNIX_EPOCH).to_string();
        let far = |nanos: i128| {
            let nanos = to_short(nanos.cast_unsigned());
            format!("{nanos}{}", &good[LEN..])
        };
        for wrong in [
            String::new(),
            "2".to_owned(),
            good[..LEN].to_owned(),
            format!("{good}2"),
            good.replace('2', "0"),
            "ñ".repeat(LEN),
            "z".repeat(2 * LEN),
            Uuid::now_v7().to_string(),
            far(i128::MAX),                       // no such time
            far(-70_000_000_000 * 1_000_000_000), // before year 0
        ] {
            assert_eq!(wrong.parse::<Cursor>(), Err(ParseCursorError), "{wrong}");
        }
    }
}
