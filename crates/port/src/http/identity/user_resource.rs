//! `UserResource` of `api/openapi/identity.yaml`, and the type every
//! relationship to a person names.
use app::io::Me;
use common::jsonapi::{Resource, ResourceType};
use serde::Serialize;

pub(crate) const USERS: ResourceType = ResourceType {
    name: "users",
    read_only: &[],
};

pub(super) type UserResource = Resource<UserAttributes>;

#[derive(Debug, Serialize)]
pub(super) struct UserAttributes {
    email: String,
    roles: Vec<String>,
}

pub(super) fn user_resource(me: &Me) -> UserResource {
    let attributes = UserAttributes {
        email: me.email.as_str().to_owned(),
        roles: me.roles.iter().map(|r| r.as_str().to_owned()).collect(),
    };
    Resource::new(&USERS, me.id, attributes)
}
