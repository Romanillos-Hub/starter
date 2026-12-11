//! `POST /files`: upload a file (multipart).
use app::command::UploadFile;
use axum::{
    extract::{Multipart, State, multipart::MultipartRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use common::{auth::AuthActor, error::ApiError};
use domain::file::{FileId, FileName};
use uuid::Uuid;

use super::read_upload_form::read_upload_form;
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Response, ApiError> {
    let form = read_upload_form(multipart, state.file.max_bytes).await?;
    let id = form
        .field("id")
        .and_then(|id| Uuid::parse_str(id.trim()).ok())
        .ok_or_else(|| ApiError::invalid_request("the form needs an `id` that is a UUID"))?;
    let file = form.file.expect("read_upload guarantees the file");
    let cmd = UploadFile {
        file_id: FileId::from_uuid(id),
        actor,
        name: FileName::new(&file.file_name)?,
        bytes: file.bytes,
    };
    state.app.command.upload_file.handle(cmd).await?;
    // Relative to the API base, as the spec says.
    let location = format!("/files/{id}");
    Ok((StatusCode::CREATED, [(header::LOCATION, location)]).into_response())
}
