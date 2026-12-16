//! HTTP port for `api/openapi/file.yaml` (nested under `/api` by the
//! service). Handlers translate, call the application, translate back.
//!
//! Uploads are `multipart/form-data`, read with a size cap (`common::file`).
//! The bytes are never served by the authenticated API itself: `GET
//! /files/{id}/links` checks access and signs two short-lived paths
//! (download, and view for types a browser can show safely), and `GET
//! /files/{id}/content/{token}` serves the bytes to whoever holds one. That
//! is what lets an `<img>` or a plain link fetch a file without a bearer
//! token, on this origin, under the app's strict security policy.
//!
//! One file per operation, and one per concept they share: the port's
//! configuration, the upload form, the claims a signed link carries, and the
//! `FileResource` wire type.
mod delete_file;
mod file_http_config;
mod file_link_claims;
mod file_resource;
mod get_file;
mod get_file_content;
mod get_file_links;
mod list_files;
mod read_upload_form;
mod replace_file;
mod upload_file;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, put},
};

pub use self::file_http_config::{FileHttpConfig, LINK_LIFETIME};
use super::HttpState;

/// The paths are the API contract (plural, as in the spec).
pub fn router(config: &FileHttpConfig) -> Router<HttpState> {
    // axum's default body limit (2 MiB) would answer first, without the hub
    // error document; `read_upload` enforces the real cap.
    let upload_limit = DefaultBodyLimit::max(config.max_bytes + 64 * 1024);
    Router::new()
        .route(
            "/files",
            get(list_files::handle)
                .post(upload_file::handle)
                .layer(upload_limit),
        )
        .route(
            "/files/{id}",
            get(get_file::handle).delete(delete_file::handle),
        )
        .route(
            "/files/{id}/content",
            put(replace_file::handle).layer(upload_limit),
        )
        .route("/files/{id}/links", get(get_file_links::handle))
        .route("/files/{id}/content/{token}", get(get_file_content::handle))
}
