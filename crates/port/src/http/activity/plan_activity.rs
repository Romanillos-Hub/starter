//! `POST /activities`: plan an activity, as a draft.
use app::{command::PlanActivity, io::ActivityView};
use axum::{
    extract::{OriginalUri, State},
    response::Response,
};
use common::{
    auth::AuthActor,
    error::{ApiError, InvalidAttributes},
    jsonapi::{Document, RequestDocument},
};
use domain::activity::{ActivityId, ActivityTitle, NewActivity, Places, Schedule};
use serde::Deserialize;

use super::{
    SentMoment,
    activity_resource::{ACTIVITIES, activity_resource},
    located,
};
use crate::http::{membership::MEMBERSHIPS, organization::ORGANIZATIONS};

use crate::http::HttpState;

/// The attributes of `PlanActivityDocument`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlanActivityAttributes {
    title: String,
    starts_at: SentMoment,
    /// Absent and `null` are the same here: there is no value to keep.
    ends_at: Option<SentMoment>,
    places: u32,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    OriginalUri(uri): OriginalUri,
    mut document: RequestDocument,
) -> Result<Response, ApiError> {
    let sent = document.relationships(&ACTIVITIES, &["organization", "leader"])?;
    let organization = sent.one("organization", &ORGANIZATIONS)?;
    let leader = sent.optional("leader", &MEMBERSHIPS)?.flatten();
    let (id, sent): (ActivityId, PlanActivityAttributes) = document.create(&ACTIVITIES)?;

    let mut invalid = InvalidAttributes::default();
    let title = invalid.check("title", ActivityTitle::new(&sent.title));
    let places = invalid.check("places", Places::new(sent.places));
    let starts_at = invalid.check("startsAt", sent.starts_at.check());
    let ends_at = sent.ends_at.map(SentMoment::check).transpose();
    let ends_at = invalid.check("endsAt", ends_at);
    let schedule = starts_at
        .zip(ends_at)
        .and_then(|(start, end)| invalid.check("endsAt", Schedule::new(start, end)));
    let (Some(title), Some(places), Some(schedule)) = (title, places, schedule) else {
        return Err(invalid.into());
    };
    let cmd = PlanActivity {
        activity_id: id,
        actor,
        organization,
        activity: NewActivity {
            title,
            schedule,
            places,
            leader,
        },
    };
    let activity = state.app.command.plan_activity.handle(cmd).await;
    let view = ActivityView::from(&activity.map_err(located)?);
    Ok(Document::new(activity_resource(view)).created(&uri))
}
