use super::ActivityError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityState {
    /// Only managers see it.
    Draft,
    /// Members see it and sign up.
    Published,
    Cancelled,
}

impl ActivityState {
    /// As stored and as the API writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
            Self::Cancelled => "cancelled",
        }
    }
}

impl std::str::FromStr for ActivityState {
    type Err = ActivityError;

    fn from_str(name: &str) -> Result<Self, ActivityError> {
        [Self::Draft, Self::Published, Self::Cancelled]
            .into_iter()
            .find(|state| state.as_str() == name)
            .ok_or_else(|| ActivityError::infra(format!("unknown activity state {name:?}")))
    }
}
