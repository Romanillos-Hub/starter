//! Reads the `multipart/form-data` of an upload or a replace, with the size
//! cap (`common::file::read_upload`), turning what goes wrong into the
//! file errors the API documents.
use axum::extract::{Multipart, multipart::MultipartRejection};
use common::{
    error::ApiError,
    file::{self, UploadError, UploadForm},
};
use domain::file::FileError;

pub(super) async fn read_upload_form(
    multipart: Result<Multipart, MultipartRejection>,
    max_bytes: usize,
) -> Result<UploadForm, ApiError> {
    let mut multipart = multipart.map_err(ApiError::invalid_request)?;
    file::read_upload(&mut multipart, "file", max_bytes)
        .await
        .map_err(|e| match e {
            UploadError::TooLarge { max } => FileError::TooLarge { max: max as u64 }.into(),
            UploadError::Empty => FileError::Empty.into(),
            UploadError::MissingFile(_) => FileError::Missing.into(),
            UploadError::Malformed => ApiError::invalid_request(e),
        })
}
