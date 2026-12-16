use super::ActivityError;

/// How many people fit: 1 to 10 000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Places(u32);

impl Places {
    pub const MIN: u32 = 1;
    pub const MAX: u32 = 10_000;

    pub fn new(places: u32) -> Result<Self, ActivityError> {
        if (Self::MIN..=Self::MAX).contains(&places) {
            Ok(Self(places))
        } else {
            Err(ActivityError::PlacesInvalid)
        }
    }
    pub fn get(self) -> u32 {
        self.0
    }
}
