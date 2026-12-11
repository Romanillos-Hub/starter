use common::file::Disposition;
use domain::{Actor, Role, UserId};
use uuid::Uuid;

/// What a signed link says: which file, for whom, shown or saved. Written
/// as `<file>|<user>|<a or m>|<i or a>`; only `get_file_content` reads it back.
pub(super) struct FileLinkClaims {
    pub(super) file: Uuid,
    pub(super) actor: Actor,
    pub(super) disposition: Disposition,
}

impl FileLinkClaims {
    pub(super) fn encode(&self) -> String {
        let role = match self.actor.role {
            Role::Admin => 'a',
            Role::Member => 'm',
        };
        let disposition = match self.disposition {
            Disposition::Inline => 'i',
            Disposition::Attachment => 'a',
        };
        format!(
            "{}|{}|{role}|{disposition}",
            self.file,
            self.actor.id.as_uuid()
        )
    }

    pub(super) fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.split('|');
        let file = Uuid::parse_str(parts.next()?).ok()?;
        let user = Uuid::parse_str(parts.next()?).ok()?;
        let role = match parts.next()? {
            "a" => Role::Admin,
            "m" => Role::Member,
            _ => return None,
        };
        let disposition = match parts.next()? {
            "i" => Disposition::Inline,
            "a" => Disposition::Attachment,
            _ => return None,
        };
        parts.next().is_none().then_some(Self {
            file,
            actor: Actor {
                id: UserId::from_uuid(user),
                role,
            },
            disposition,
        })
    }
}
