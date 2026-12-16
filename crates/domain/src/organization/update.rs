use time::OffsetDateTime;

use super::{
    Member, Organization, OrganizationError, OrganizationEvent, OrganizationName,
    OrganizationRenamed,
};

impl Organization {
    /// `None`, or the name it already has, changes nothing.
    pub fn rename(
        &mut self,
        by: &Member,
        name: Option<OrganizationName>,
        now: OffsetDateTime,
    ) -> Result<Vec<OrganizationEvent>, OrganizationError> {
        by.must_manage()?;
        let Some(name) = name.filter(|name| *name != self.name) else {
            return Ok(Vec::new());
        };
        self.name = name;
        self.updated_at = now;
        Ok(vec![OrganizationEvent::Renamed(OrganizationRenamed {
            organization_id: self.id,
            renamed_by: by.user,
        })])
    }
}
