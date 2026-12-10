//! Reading environment variables into typed values. Configuration is read
//! once at startup by the composition root; `lookup` is `std::env::var` in
//! `main` and a map in tests. Every error names the variable, and none
//! echoes the value of a variable that may hold a secret.
use std::{fmt::Display, str::FromStr};

/// A source of variables where blank counts as unset, so `FOO=` in a .env
/// file means "use the default".
pub struct Env<L> {
    lookup: L,
}

impl<L: Fn(&str) -> Option<String>> Env<L> {
    pub fn new(lookup: L) -> Self {
        Self { lookup }
    }

    /// Trimmed; `None` when unset or blank.
    pub fn get(&self, name: &str) -> Option<String> {
        (self.lookup)(name)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    }

    /// Untrimmed (passwords may start or end with a space); `None` when
    /// unset or empty.
    pub fn raw(&self, name: &str) -> Option<String> {
        (self.lookup)(name).filter(|v| !v.is_empty())
    }

    /// `true`/`1` or `false`/`0`; `default` when unset.
    pub fn bool(&self, name: &str, default: bool) -> Result<bool, String> {
        match self.get(name).as_deref() {
            None => Ok(default),
            Some("true" | "1") => Ok(true),
            Some("false" | "0") => Ok(false),
            Some(other) => Err(format!("{name} must be true or false, got {other:?}")),
        }
    }

    /// Parsed with `FromStr`; `default` when unset. `expected` completes
    /// "NAME must be ..." in the error.
    pub fn parse<T>(&self, name: &str, default: &str, expected: &str) -> Result<T, String>
    where
        T: FromStr,
        T::Err: Display,
    {
        self.get(name)
            .as_deref()
            .unwrap_or(default)
            .parse()
            .map_err(|e| format!("{name} must be {expected}: {e}"))
    }

    /// A number greater than zero; `default` when unset.
    pub fn positive(&self, name: &str, default: usize, unit: &str) -> Result<usize, String> {
        match self.get(name) {
            None => Ok(default),
            Some(raw) => raw.parse::<usize>().ok().filter(|n| *n > 0).ok_or(format!(
                "{name} must be a positive number of {unit}, got {raw:?}"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(vars: &'static [(&'static str, &'static str)]) -> Env<impl Fn(&str) -> Option<String>> {
        Env::new(move |name: &str| {
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn blank_is_unset() {
        assert_eq!(env(&[("A", "  ")]).get("A"), None);
        assert_eq!(env(&[("A", " x ")]).get("A").as_deref(), Some("x"));
    }

    #[test]
    fn typed_values_name_the_variable() {
        let e = env(&[("ON", "yes"), ("N", "0"), ("P", "x")]);
        assert_eq!(e.bool("OFF", true), Ok(true));
        assert!(e.bool("ON", true).unwrap_err().starts_with("ON must be"));
        assert!(
            e.positive("N", 1, "bytes")
                .unwrap_err()
                .starts_with("N must be")
        );
        assert!(
            e.parse::<u16>("P", "1", "a port")
                .unwrap_err()
                .starts_with("P must be a port")
        );
        assert_eq!(e.parse::<u16>("Q", "8", "a port"), Ok(8));
    }
}
