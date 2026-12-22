//! Lists whose order the client chooses: by one of a few fields, ascending
//! or descending, and for equal values by id. Same idea as `Cursor`: a page
//! starts after a position, never at an offset.
use std::{fmt, str::FromStr};

use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, UtcOffset};
use unicode_normalization::{UnicodeNormalization as _, char::is_combining_mark};
use uuid::Uuid;

use super::{Page, PageRequest, ParseCursorError};

/// The fields a list can be ordered by: an enum, one variant per field.
pub trait SortField: Copy + Eq + Send + Sync + 'static {
    /// Each field and its name in the API. Every one needs an index.
    const ALL: &'static [(&'static str, Self)];
    /// Whether its key is a `SortKey::Text` and not a `SortKey::Time`.
    fn is_text(self) -> bool;
}

/// A field and a direction. As text, `startsAt` or `-startsAt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort<F> {
    pub field: F,
    pub descending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a field this list can be ordered by")]
pub struct ParseSortError;

impl<F: SortField> FromStr for Sort<F> {
    type Err = ParseSortError;

    fn from_str(text: &str) -> Result<Self, ParseSortError> {
        let (name, descending) = match text.strip_prefix('-') {
            Some(name) => (name, true),
            None => (text, false),
        };
        let found = F::ALL.iter().find(|(known, _)| *known == name);
        found
            .map(|(_, field)| Self {
                field: *field,
                descending,
            })
            .ok_or(ParseSortError)
    }
}

impl<F: SortField> fmt::Display for Sort<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = F::ALL.iter().find(|(_, field)| *field == self.field);
        let minus = if self.descending { "-" } else { "" };
        write!(f, "{minus}{}", name.map_or("", |(name, _)| name))
    }
}

/// What a row is ordered by.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SortKey {
    Time(#[serde(with = "time::serde::rfc3339")] OffsetDateTime),
    /// As `sort_text` writes it.
    Text(String),
}

/// How a text is ordered: without accents or capitals, so "Ágata" comes
/// before "Berta". Store it in a column of its own, next to the text. Every
/// database then agrees, whatever its collations are, if it compares bytes
/// (Postgres: `COLLATE "C"`).
pub fn sort_text(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// A position in a list in a given order. Opaque to clients, and only good
/// for the order it was made in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortedCursor {
    sort: String,
    pub key: SortKey,
    pub id: Uuid,
}

impl fmt::Display for SortedCursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let json = serde_json::to_vec(self).map_err(|_| fmt::Error)?;
        f.write_str(&BASE64_URL_SAFE_NO_PAD.encode(json))
    }
}

impl FromStr for SortedCursor {
    type Err = ParseCursorError;

    fn from_str(text: &str) -> Result<Self, ParseCursorError> {
        let json = BASE64_URL_SAFE_NO_PAD.decode(text).ok();
        let cursor: Option<Self> = json.and_then(|json| serde_json::from_slice(&json).ok());
        let mut cursor = cursor.ok_or(ParseCursorError)?;
        match &mut cursor.key {
            // The stores compare moments in UTC, and one at the edge of the
            // calendar in another zone may have no UTC form.
            SortKey::Time(at) => {
                *at = at
                    .checked_to_offset(UtcOffset::UTC)
                    .filter(|at| (0..=9999).contains(&at.year()))
                    .ok_or(ParseCursorError)?;
            }
            // A NUL is the one character a Postgres text cannot hold.
            SortKey::Text(text) if text.contains('\0') => return Err(ParseCursorError),
            SortKey::Text(_) => {}
        }
        Ok(cursor)
    }
}

/// What a caller asks for: at most `limit` items, in this order, after `after`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortedRequest<F> {
    limit: u32,
    sort: Sort<F>,
    after: Option<SortedCursor>,
}

impl<F: SortField> SortedRequest<F> {
    /// The limit as in `PageRequest`. Fails with a cursor of another order.
    pub fn new(
        limit: Option<u32>,
        sort: Sort<F>,
        after: Option<SortedCursor>,
    ) -> Result<Self, ParseCursorError> {
        let fits = |c: &SortedCursor| {
            c.sort == sort.to_string() && matches!(c.key, SortKey::Text(_)) == sort.field.is_text()
        };
        if after.as_ref().is_none_or(fits) {
            let limit = PageRequest::new(limit, None).limit();
            Ok(Self { limit, sort, after })
        } else {
            Err(ParseCursorError)
        }
    }

    pub fn sort(&self) -> Sort<F> {
        self.sort
    }

    /// The store answers the rows whose (key, id) comes after this one:
    /// greater, or less when descending. `None` is the start of the list.
    pub fn after(&self) -> Option<&SortedCursor> {
        self.after.as_ref()
    }

    /// One item more than the page holds: if it arrives, there is a next page.
    pub fn fetch(&self) -> u32 {
        self.limit + 1
    }

    /// From what the store returned for `fetch()` items; `key` says what an
    /// item is ordered by in this request's field.
    pub fn page<T>(
        &self,
        mut fetched: Vec<T>,
        key: impl Fn(F, &T) -> (SortKey, Uuid),
    ) -> Page<T, SortedCursor> {
        let limit = self.limit as usize;
        let more = fetched.len() > limit;
        fetched.truncate(limit);
        let next = fetched.last().filter(|_| more).map(|last| {
            let (key, id) = key(self.sort.field, last);
            SortedCursor {
                sort: self.sort.to_string(),
                key,
                id,
            }
        });
        Page {
            items: fetched,
            next,
        }
    }

    /// The same page from everything at once: what a database does, for the
    /// memory adapters.
    pub fn page_of_all<T>(
        &self,
        mut items: Vec<T>,
        key: impl Fn(F, &T) -> (SortKey, Uuid),
    ) -> Page<T, SortedCursor> {
        let position = |item: &T| key(self.sort.field, item);
        items.sort_by_key(position);
        if self.sort.descending {
            items.reverse();
        }
        if let Some(after) = &self.after {
            let after = (after.key.clone(), after.id);
            items.retain(|item| {
                if self.sort.descending {
                    position(item) < after
                } else {
                    position(item) > after
                }
            });
        }
        items.truncate(self.fetch() as usize);
        self.page(items, &key)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Field {
        Name,
        Born,
    }

    impl SortField for Field {
        const ALL: &'static [(&'static str, Self)] = &[("name", Self::Name), ("born", Self::Born)];
        fn is_text(self) -> bool {
            self == Self::Name
        }
    }

    fn request(sort: &str, after: Option<SortedCursor>) -> SortedRequest<Field> {
        SortedRequest::new(Some(2), sort.parse().unwrap(), after).unwrap()
    }

    #[test]
    fn sorts_are_read_and_written_as_the_api_says() {
        for text in ["name", "-born"] {
            assert_eq!(text.parse::<Sort<Field>>().unwrap().to_string(), text);
        }
        for wrong in ["", "-", "age", "--name", "name,born", "Name"] {
            assert!(wrong.parse::<Sort<Field>>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn accents_and_capitals_do_not_count() {
        let mut names = ["Zoe", "ágata", "Berta", "Ñandú", "óscar", "nube"];
        names.sort_by_key(|name| sort_text(name));
        assert_eq!(names, ["ágata", "Berta", "Ñandú", "nube", "óscar", "Zoe"]);
    }

    #[test]
    fn the_pages_follow_one_another_in_both_directions() {
        let people: Vec<(String, Uuid)> = ["c", "a", "b", "a", "d"]
            .map(|name| (name.to_owned(), Uuid::now_v7()))
            .to_vec();
        let key = |_, (name, id): &(String, Uuid)| (SortKey::Text(name.clone()), *id);
        let mut expected = people.clone();
        expected.sort();
        for sort in ["name", "-name"] {
            let (mut seen, mut after) = (Vec::new(), None);
            loop {
                let page = request(sort, after).page_of_all(people.clone(), key);
                seen.extend(page.items);
                let Some(next) = page.next else { break };
                after = Some(next.to_string().parse().unwrap());
            }
            assert_eq!(seen, expected, "{sort}");
            expected.reverse();
        }
    }

    #[test]
    fn a_cursor_is_only_good_for_its_own_order() {
        let cursor = |sort: &str, key| SortedCursor {
            sort: sort.to_owned(),
            key,
            id: Uuid::now_v7(),
        };
        let born = SortKey::Time(datetime!(2026-12-16 10:00:00.123456 UTC));
        let good = cursor("-born", born.clone());
        assert_eq!(good.to_string().parse(), Ok(good.clone()));
        let sort = |text: &str| text.parse::<Sort<Field>>().unwrap();
        assert!(SortedRequest::new(None, sort("-born"), Some(good.clone())).is_ok());
        assert!(SortedRequest::new(None, sort("born"), Some(good)).is_err());
        let forged = cursor("name", born);
        assert!(SortedRequest::new(None, sort("name"), Some(forged)).is_err());
        let nul = cursor("name", SortKey::Text("a\0".into())).to_string();
        for wrong in ["", "2", "e30", nul.as_str()] {
            assert_eq!(wrong.parse::<SortedCursor>(), Err(ParseCursorError));
        }
        // The stores ask for the moment in UTC, where these are in the years
        // 10000 and -1.
        for edge in [
            datetime!(9999-12-31 23:59:59 -23:59),
            datetime!(0000-01-01 00:00:00 +23:59),
        ] {
            let crafted = cursor("-born", SortKey::Time(edge)).to_string();
            assert_eq!(crafted.parse::<SortedCursor>(), Err(ParseCursorError));
        }
        let elsewhere = cursor("-born", SortKey::Time(datetime!(2026-12-16 11:00 +1)));
        let read: SortedCursor = elsewhere.to_string().parse().unwrap();
        assert_eq!(read, elsewhere);
        assert!(matches!(read.key, SortKey::Time(at) if at.offset().is_utc()));
    }
}
