//! `POST /files`: upload a file (multipart).
use app::{command::UploadFile, io::FileView};
use axum::{
    extract::{Multipart, OriginalUri, State, multipart::MultipartRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::file::{FileId, FileName};

use super::{file_resource::file_resource, read_upload_form::read_upload_form};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    OriginalUri(uri): OriginalUri,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Response, ApiError> {
    let form = read_upload_form(multipart, state.file.max_bytes).await?;
    let id = form
        .field("id")
        .and_then(|id| id.trim().parse::<FileId>().ok())
        .ok_or_else(|| ApiError::invalid_request("the form needs an `id` like `file_...`"))?;
    let file = form.file.expect("read_upload guarantees the file");
    let cmd = UploadFile {
        file_id: id,
        actor,
        name: FileName::new(&file.file_name)?,
        bytes: file.bytes,
    };
    let file = state.app.command.upload_file.handle(cmd).await?;
    let document = Document::new(file_resource(FileView::from(&file)));
    let location = format!("{}/{id}", uri.path());
    Ok((
        StatusCode::CREATED,
        [(header::LOCATION, location)],
        document,
    )
        .into_response())
}
