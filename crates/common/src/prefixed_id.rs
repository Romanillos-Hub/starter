//! Ids as the outside world sees them: `note_2HtQUwPKVvfDfZquL3oTVM`. A
//! prefix of 2 to 4 letters says what the id names, so one found in a log, a
//! URL or an email explains itself and cannot be used where another kind is
//! expected; the rest is the UUID as the Python `shortuuid` package writes it.
//!
//! An id IS a UUID: that is what the domain holds and what repositories
//! store (`as_uuid` / `from_uuid`, the database's native type, no prefix).
//! The prefixed form is its only TEXT form (`Display`, `FromStr`, serde), so
//! the API, tokens, events and logs get it without converting anything.
//!
//! Every stored entity declares its own type, in its own file:
//!
//! ```
//! common::prefixed_id! {
//!     /// Chosen by the client.
//!     pub struct InvoiceId("inv");
//! }
//! let id = InvoiceId::generate();
//! assert!(id.to_string().starts_with("inv_"));
//! assert_eq!(id.to_string().parse(), Ok(id));
//! ```
//!
//! A prefix that is not 2 to 4 lowercase letters does not compile:
//!
//! ```compile_fail
//! common::prefixed_id! { pub struct InvoiceId("invoice"); }
//! let id = InvoiceId::generate();
//! ```
pub use serde;
pub use uuid::Uuid;

/// `shortuuid`'s default alphabet: no `0`, `1`, `I`, `O` or `l`. It is in
/// ASCII order and the text has a fixed width, so ids sort as their UUIDs do
/// (v7: by creation time).
const ALPHABET: &[u8; 57] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const BASE: u128 = ALPHABET.len() as u128;
/// What 128 bits need in base 57.
pub(crate) const LEN: usize = 22;

/// The text is not an id of the expected kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("expected an id like `{prefix}_` and {LEN} letters and digits")]
pub struct ParseIdError {
    prefix: &'static str,
}

/// 128 bits as `LEN` letters and digits, always the same ones.
pub(crate) fn to_short(mut number: u128) -> String {
    let mut short = [ALPHABET[0]; LEN];
    for place in short.iter_mut().rev() {
        *place = ALPHABET[(number % BASE) as usize];
        number /= BASE;
    }
    short.map(char::from).iter().collect()
}

/// The reverse of [`to_short`]; `None` for anything it does not write.
pub(crate) fn from_short(short: &str) -> Option<u128> {
    if short.len() != LEN {
        return None;
    }
    short.bytes().try_fold(0u128, |number, letter| {
        let digit = ALPHABET.binary_search(&letter).ok()?;
        // Overflow: 22 letters can say a little more than 128 bits.
        number.checked_mul(BASE)?.checked_add(digit as u128)
    })
}

/// `<prefix>_<shortuuid>`. Used by the `prefixed_id!` types.
pub fn format(prefix: &str, id: Uuid) -> String {
    format!("{prefix}_{}", to_short(id.as_u128()))
}

/// The reverse of [`format`], and strict: every id has exactly one text
/// form, so a bare UUID, another prefix or a wrong length is an error.
pub fn parse(prefix: &'static str, text: &str) -> Result<Uuid, ParseIdError> {
    text.strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('_'))
        .and_then(from_short)
        .map(Uuid::from_u128)
        .ok_or(ParseIdError { prefix })
}

/// Evaluated at compile time by `prefixed_id!`.
pub const fn is_valid_prefix(prefix: &str) -> bool {
    let letters = prefix.as_bytes();
    let mut i = 0;
    while i < letters.len() {
        if !letters[i].is_ascii_lowercase() {
            return false;
        }
        i += 1;
    }
    2 <= letters.len() && letters.len() <= 4
}

/// Declares the id type of an entity: see the [module](crate::prefixed_id).
#[macro_export]
macro_rules! prefixed_id {
    ($(#[$meta:meta])* $vis:vis struct $name:ident($prefix:literal);) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis struct $name($crate::prefixed_id::Uuid);

        const _: () = assert!(
            $crate::prefixed_id::is_valid_prefix($prefix),
            "an id prefix is 2 to 4 lowercase letters"
        );

        impl $name {
            pub const PREFIX: &'static str = $prefix;

            /// A new id (UUID v7: ids sort by creation time).
            pub fn generate() -> Self {
                Self($crate::prefixed_id::Uuid::now_v7())
            }
            /// For repositories: the stored UUID.
            pub fn from_uuid(id: $crate::prefixed_id::Uuid) -> Self {
                Self(id)
            }
            /// For repositories: what to store. Anything people or other
            /// systems read uses the text form (`Display`, serde) instead.
            pub fn as_uuid(&self) -> $crate::prefixed_id::Uuid {
                self.0
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.pad(&$crate::prefixed_id::format(Self::PREFIX, self.0))
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Display::fmt(self, f)
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::prefixed_id::ParseIdError;

            fn from_str(text: &str) -> ::std::result::Result<Self, Self::Err> {
                $crate::prefixed_id::parse(Self::PREFIX, text).map(Self)
            }
        }

        impl $crate::prefixed_id::serde::Serialize for $name {
            fn serialize<S: $crate::prefixed_id::serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::std::result::Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> $crate::prefixed_id::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::prefixed_id::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::std::result::Result<Self, D::Error> {
                <::std::string::String as $crate::prefixed_id::serde::Deserialize>::deserialize(
                    deserializer,
                )?
                .parse()
                .map_err($crate::prefixed_id::serde::de::Error::custom)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    crate::prefixed_id! { struct ThingId("thg"); }

    /// Made with Python: `shortuuid.encode(uuid.UUID(...))`, shortuuid 1.0.13.
    /// The frontend checks the same ones (`web/src/lib/lib.test.ts`).
    const FROM_PYTHON: [(&str, &str); 6] = [
        (
            "00000000-0000-0000-0000-000000000000",
            "2222222222222222222222",
        ),
        (
            "00000000-0000-0000-0000-000000000001",
            "2222222222222222222223",
        ),
        (
            "01901234-5678-7fff-bfff-ffffffffffff",
            "2HrQ9WaW2S6iTBo7PNA8o9",
        ),
        (
            "0190f5a0-0000-7000-8000-000000000000",
            "2HtQUwPKVvfDfZquL3oTVM",
        ),
        (
            "3b1f8b40-222c-4a6e-b77e-779d5a94e21c",
            "CXc85b4rqinB7s5J52TRYb",
        ),
        (
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "oZEq7ovRbLq6UnGMPwc8B5",
        ),
    ];

    #[test]
    fn an_id_is_its_prefix_and_what_python_shortuuid_writes() {
        for (uuid, short) in FROM_PYTHON {
            let id = ThingId::from_uuid(uuid.parse().unwrap());
            let text = format!("thg_{short}");
            assert_eq!(id.to_string(), text);
            assert_eq!(text.parse(), Ok(id));
            assert_eq!(serde_json::to_value(id).unwrap(), text);
            assert_eq!(serde_json::from_value::<ThingId>(text.into()).unwrap(), id);
        }
    }

    #[test]
    fn anything_else_is_not_an_id() {
        for wrong in [
            "",
            "thg_",
            "2HtQUwPKVvfDfZquL3oTVM",                   // no prefix
            "note_2HtQUwPKVvfDfZquL3oTVM",              // another entity's
            "THG_2HtQUwPKVvfDfZquL3oTVM",               // prefixes are lowercase
            "thg-2HtQUwPKVvfDfZquL3oTVM",               // wrong separator
            "thg_2HtQUwPKVvfDfZquL3oTV",                // short
            "thg_2HtQUwPKVvfDfZquL3oTVM2",              // long
            "thg_0HtQUwPKVvfDfZquL3oTVM",               // `0` is not in the alphabet
            "thg_oZEq7ovRbLq6UnGMPwc8B6",               // one more than 128 bits
            "thg_zzzzzzzzzzzzzzzzzzzzzz",               // far more than 128 bits
            "0190f5a0-0000-7000-8000-000000000000",     // a bare UUID
            "thg_0190f5a0-0000-7000-8000-000000000000", // a UUID, prefixed
        ] {
            assert!(wrong.parse::<ThingId>().is_err(), "{wrong}");
            assert!(serde_json::from_value::<ThingId>(wrong.into()).is_err());
        }
    }

    #[test]
    fn a_new_id_is_a_version_7_uuid() {
        assert_eq!(ThingId::generate().as_uuid().get_version_num(), 7);
    }

    #[test]
    fn the_text_sorts_as_the_uuid() {
        let id = |uuid: &str| ThingId::from_uuid(uuid.parse().unwrap());
        for pair in FROM_PYTHON.windows(2) {
            let (a, b) = (id(pair[0].0), id(pair[1].0));
            assert!(a < b && a.to_string() < b.to_string());
        }
    }

    #[test]
    fn prefixes_are_2_to_4_lowercase_letters() {
        for good in ["cu", "inv", "note"] {
            assert!(is_valid_prefix(good), "{good}");
        }
        for bad in ["", "n", "notes", "Note", "n1", "a_b"] {
            assert!(!is_valid_prefix(bad), "{bad}");
        }
    }
}
