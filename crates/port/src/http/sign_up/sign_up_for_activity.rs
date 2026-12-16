//! `POST /sign-ups`: take a place in the activity the relationship names.
use app::{command::SignUp, io::SignUpView};
use axum::{
    extract::{OriginalUri, State},
    response::Response,
};
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, RequestDocument},
};
use domain::activity::{ActivityError, SignUpId};
use serde::Deserialize;

use super::sign_up_resource::{SIGN_UPS, sign_up_resource};
use crate::http::activity::ACTIVITIES;

use crate::http::HttpState;

/// The server sets them all; sending one is refused.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoAttributes {}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    OriginalUri(uri): OriginalUri,
    mut document: RequestDocument,
) -> Result<Response, ApiError> {
    let sent = document.relationships(&SIGN_UPS, &["activity"])?;
    let activity = sent.one("activity", &ACTIVITIES)?;
    let (id, NoAttributes {}): (SignUpId, _) = document.create(&SIGN_UPS)?;
    let cmd = SignUp {
        sign_up_id: id,
        actor,
        activity,
    };
    let sign_up = state.app.command.sign_up.handle(cmd).await;
    let sign_up = sign_up.map_err(|e| {
        let at = match e {
            ActivityError::SignUpAlreadyExists => "/data/id",
            ActivityError::NotFound
            | ActivityError::Closed
            | ActivityError::Full
            | ActivityError::AlreadySignedUp => "/data/relationships/activity/data",
            e => return e.into(),
        };
        ApiError::from(e).at(at)
    })?;
    Ok(Document::new(sign_up_resource(&SignUpView::from(&sign_up))).created(&uri))
}
