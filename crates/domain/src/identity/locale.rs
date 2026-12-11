use super::IdentityError;

/// The language the user reads: `es`, or `es-ES` when the region matters
/// (a BCP 47 language tag, limited to language + optional region).
///
/// The API itself is never translated (the frontend translates error slugs).
/// This exists for text the BACKEND writes with no frontend involved: emails,
/// generated documents, push notifications. Those are produced in event
/// handlers, long after the request and its `Accept-Language` are gone, so
/// the stored locale is the only reliable source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Locale(String);

impl Locale {
    /// Accepts what browsers and people actually send (`ES`, `es_es`) and
    /// stores the canonical form (`es`, `es-ES`).
    pub fn parse(raw: &str) -> Result<Self, IdentityError> {
        let raw = raw.trim().replace('_', "-");
        let (language, region) = match raw.split_once('-') {
            Some((language, region)) => (language, Some(region)),
            None => (raw.as_str(), None),
        };
        let letters = |s: &str, range: std::ops::RangeInclusive<usize>| {
            range.contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphabetic())
        };
        if !letters(language, 2..=3) || region.is_some_and(|r| !letters(r, 2..=2)) {
            return Err(IdentityError::InvalidLocale);
        }
        let language = language.to_ascii_lowercase();
        Ok(Self(match region {
            Some(region) => format!("{language}-{}", region.to_ascii_uppercase()),
            None => language,
        }))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// `es` for both `es` and `es-ES`: what a template function matches on
    /// first, falling back to the service's default language.
    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_is_normalised_and_validated() {
        for (raw, canonical) in [
            ("es", "es"),
            (" ES ", "es"),
            ("es_es", "es-ES"),
            ("pt-br", "pt-BR"),
        ] {
            assert_eq!(Locale::parse(raw).unwrap().as_str(), canonical);
        }
        assert_eq!(Locale::parse("es-ES").unwrap().language(), "es");
        for bad in [
            "", "e", "spanish", "es-", "es-ESP", "es-E1", "es-ES-x", "../x",
        ] {
            assert!(Locale::parse(bad).is_err(), "{bad:?}");
        }
    }
}
