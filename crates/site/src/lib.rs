//! The public site: indexable pages rendered by the project's own server on
//! the site's host (`SITE_URL`), next to the app on `APP_URL`
//! (`ports::hosts`). Content is Markdown compiled into the binary
//! (`content.rs`, `content/`, `templates/`); the one use case is the contact
//! form. See hub-backend `references/public-site.md`.
pub mod adapters;
pub mod app;
pub mod content;
pub mod domain;
pub mod ports;
