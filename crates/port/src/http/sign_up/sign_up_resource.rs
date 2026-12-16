//! `SignUpResource` of `api/openapi/sign_up.yaml`.
use app::io::SignUpView;
use common::jsonapi::{Resource, ResourceType, ToOne};
use serde::Serialize;
use time::OffsetDateTime;

use crate::http::{activity::ACTIVITIES, membership::MEMBERSHIPS};

pub(super) const SIGN_UPS: ResourceType = ResourceType {
    name: "sign-ups",
    read_only: &["participant", "state", "createdAt", "updatedAt"],
};

pub(super) type SignUpResource = Resource<SignUpAttributes, SignUpRelationships>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SignUpAttributes {
    state: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub(super) struct SignUpRelationships {
    activity: ToOne,
    participant: ToOne,
}

pub(super) fn sign_up_resource(sign_up: &SignUpView) -> SignUpResource {
    let attributes = SignUpAttributes {
        state: sign_up.state.as_str(),
        created_at: sign_up.created_at,
        updated_at: sign_up.updated_at,
    };
    Resource::new(&SIGN_UPS, sign_up.id, attributes).with_relationships(SignUpRelationships {
        activity: ToOne::new(&ACTIVITIES, sign_up.activity_id),
        participant: ToOne::new(&MEMBERSHIPS, sign_up.participant_id),
    })
}
