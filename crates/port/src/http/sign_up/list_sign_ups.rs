//! `GET /sign-ups`: the caller's own, or those for one activity with
//! `filter[activity]`.
use app::query::ListSignUps;
use axum::extract::State;
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, Parameters},
};
use serde::Serialize;

use super::sign_up_resource::{SignUpResource, sign_up_resource};
use crate::http::{
    activity::{ActivityResource, activity_resource},
    membership::{MembershipResource, membership_resource},
};

use crate::http::HttpState;

/// `included` mixes both kinds; each says its own `type`.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum Included {
    Activity(ActivityResource),
    Participant(MembershipResource),
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    parameters: Parameters,
) -> Result<Document<Vec<SignUpResource>, Included>, ApiError> {
    let include = parameters.include(&["activity", "participant"])?;
    let query = ListSignUps {
        actor,
        activity: parameters.filter("activity")?,
        page: parameters.page()?,
        with_activities: include.has("activity"),
        with_participants: include.has("participant"),
    };
    let found = state.app.query.list_sign_ups.handle(query).await?;
    let asked = found.activities.is_some() || found.participants.is_some();
    let activities = found.activities.into_iter().flatten();
    let participants = found.participants.into_iter().flatten();
    let included = activities
        .map(|activity| Included::Activity(activity_resource(activity)))
        .chain(participants.map(|one| Included::Participant(membership_resource(one))))
        .collect();
    Ok(parameters
        .document(found.page, |sign_up| sign_up_resource(&sign_up))
        .with_included(asked.then_some(included)))
}
