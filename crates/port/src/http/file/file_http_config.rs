//! What the file port needs besides the application: how signed links
//! are made, and how large an upload may be.
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use common::file::LinkSigner;

/// How long a signed link works. Long enough to load a page and click,
/// short enough that a link copied out of the page is soon worthless.
pub const LINK_LIFETIME: Duration = Duration::from_mins(5);

/// What the port needs besides the application.
#[derive(Clone)]
pub struct FileHttpConfig {
    pub(super) links: LinkSigner,
    pub(super) max_bytes: usize,
    pub(super) link_lifetime: Duration,
    /// Where the server nests this router; links are absolute paths.
    pub(super) base_path: String,
    /// Unix seconds; replaced in tests to see links expire.
    pub(super) now: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl FileHttpConfig {
    pub fn new(links: LinkSigner, max_bytes: usize) -> Self {
        Self {
            links,
            max_bytes,
            link_lifetime: LINK_LIFETIME,
            base_path: "/api".to_owned(),
            now: Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
            }),
        }
    }

    #[must_use]
    pub fn with_clock(mut self, now: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        self.now = Arc::new(now);
        self
    }
}
