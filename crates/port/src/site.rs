//! The public site: indexable pages rendered by the server on the site's
//! host (`SITE_URL`), next to the app on `APP_URL` (`host`). Content is
//! Markdown compiled into the binary (`content.rs`, the project's root
//! `site/content/` and `site/templates/`); the one use case is the contact
//! form. See hub-backend `references/public-site.md`.
pub mod content;
pub mod host;
pub mod page;
