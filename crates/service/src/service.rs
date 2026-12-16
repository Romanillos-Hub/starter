//! `Service`: everything the units need, each piece built once, by a getter
//! that builds it on first use. What a unit asks for, it builds: the `event`
//! unit asks only for the database and storage (never the application or
//! the token keys, so it cannot write a key file), and the `http` unit asks
//! for everything. The getters are lazy, but `http` calls the database,
//! storage and mailer getters while building its health checks, so a bad
//! `DATABASE_URL`, storage or mail setting fails the start (fail-fast), not
//! the first request. Constructor injection, nothing clever: every adapter
//! is chosen here, and nothing below knows which database is running.
use std::sync::{Arc, Mutex};

use app::{Application, mailer::Mailer, storage::FileStorage};
use common::telemetry::Telemetry;
use tokio::sync::{Notify, OnceCell};

use crate::{
    adapter::Adapters,
    app::Auth,
    config::{BootstrapAdminConfig, Config},
    db::{self, Db},
};

pub struct Service {
    config: Config,
    /// `None` in tests: telemetry is process-global.
    telemetry: Option<Arc<Telemetry>>,
    /// Taken by the first `bootstrap_admin()`.
    bootstrap_admin: Mutex<Option<BootstrapAdminConfig>>,
    /// Pinged by the repositories after each commit, so a dispatcher in this
    /// process delivers at once instead of at its next poll.
    wake: Arc<Notify>,
    db: OnceCell<Db>,
    adapters: OnceCell<Adapters>,
    storage: OnceCell<Arc<dyn FileStorage>>,
    mailer: OnceCell<Arc<dyn Mailer>>,
    auth: OnceCell<Auth>,
    app: OnceCell<Arc<Application>>,
}

impl Service {
    pub fn new(mut config: Config, telemetry: Option<Arc<Telemetry>>) -> Self {
        let bootstrap_admin = Mutex::new(config.bootstrap_admin.take());
        Self {
            config,
            telemetry,
            bootstrap_admin,
            wake: Arc::new(Notify::new()),
            db: OnceCell::new(),
            adapters: OnceCell::new(),
            storage: OnceCell::new(),
            mailer: OnceCell::new(),
            auth: OnceCell::new(),
            app: OnceCell::new(),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn telemetry(&self) -> Option<&Arc<Telemetry>> {
        self.telemetry.as_ref()
    }

    pub fn wake(&self) -> Arc<Notify> {
        self.wake.clone()
    }

    /// The database, connected and migrated.
    pub async fn db(&self) -> anyhow::Result<&Db> {
        self.db
            .get_or_try_init(|| async {
                let db = db::connect(&self.config.database)
                    .await
                    .map_err(anyhow::Error::from_boxed)?;
                if let Some(telemetry) = &self.telemetry {
                    db.observe(telemetry);
                }
                Ok(db)
            })
            .await
    }

    pub async fn adapters(&self) -> anyhow::Result<&Adapters> {
        self.adapters
            .get_or_try_init(|| async { Ok(Adapters::new(self.db().await?, &self.wake)) })
            .await
    }

    /// File storage: S3 when `S3_BUCKET` is set, else `./data/files`. One
    /// client, shared by everything that stores files.
    pub async fn storage(&self) -> anyhow::Result<&Arc<dyn FileStorage>> {
        self.storage
            .get_or_try_init(|| async {
                Ok(crate::adapter::storage(
                    self.config.s3.as_ref(),
                    &self.config.default_files_dir,
                )?)
            })
            .await
    }

    pub async fn mailer(&self) -> anyhow::Result<&Arc<dyn Mailer>> {
        self.mailer
            .get_or_try_init(|| async {
                crate::adapter::mailer(
                    self.config.smtp_url.as_deref(),
                    self.config.mail_from.as_deref(),
                )
                .map_err(anyhow::Error::msg)
            })
            .await
    }

    /// The token signer and checker.
    pub async fn auth(&self) -> anyhow::Result<&Auth> {
        self.auth
            .get_or_try_init(|| async { crate::app::auth(&self.config) })
            .await
    }

    /// Create the bootstrap admin, if configured; only the first call does
    /// anything.
    pub async fn bootstrap_admin(&self) -> anyhow::Result<()> {
        // Build the application first: if that fails, the config stays for a retry.
        let app = self.app().await?;
        let bootstrap = self.bootstrap_admin.lock().expect("lock").take();
        crate::app::bootstrap_admin(&self.config, app, bootstrap).await
    }

    pub async fn app(&self) -> anyhow::Result<&Arc<Application>> {
        self.app
            .get_or_try_init(|| async {
                let storage = self.storage().await?.clone();
                Ok(Arc::new(crate::app::application(
                    &self.config,
                    self.adapters().await?,
                    storage,
                    self.auth().await?,
                )))
            })
            .await
    }

    /// Close what was opened. Closing the pool lets SQLite checkpoint its
    /// WAL into the main file.
    pub async fn close(&self) {
        if let Some(db) = self.db.get() {
            db.clone().close().await;
        }
    }

    /// A service for tests: the first database backend this build keeps
    /// (SQLite on a temp file; Postgres or libSQL from `TEST_POSTGRES_URL`
    /// / `LIBSQL_TEST_URL`, `None` when unset), files and the signing key in
    /// the returned temp folder, no telemetry.
    #[cfg(test)]
    pub fn for_test() -> Option<(Self, tempfile::TempDir)> {
        Self::for_test_with(|_| {})
    }

    /// The same, with settings of the test's own.
    #[cfg(test)]
    pub fn for_test_with(change: impl FnOnce(&mut Config)) -> Option<(Self, tempfile::TempDir)> {
        let dir = tempfile::tempdir().expect("temp dir");
        // The first backend this build keeps, in this order.
        let vars: Option<Vec<(&str, String)>> = None
            // db:sqlite:begin
            .or_else(|| Some(Vec::new()))
            // db:sqlite:end
            // db:postgres:begin
            .or_else(|| {
                let url = std::env::var("TEST_POSTGRES_URL").ok()?;
                Some(vec![("DATABASE_URL", url)])
            })
            // db:postgres:end
            // db:libsql:begin
            .or_else(|| {
                let url = std::env::var("LIBSQL_TEST_URL").ok()?;
                let mut vars = vec![("DATABASE_URL", url)];
                if let Ok(token) = std::env::var("LIBSQL_TEST_AUTH_TOKEN") {
                    vars.push(("DATABASE_AUTH_TOKEN", token));
                }
                Some(vars)
            })
            // db:libsql:end
            ;
        let Some(vars) = vars else {
            eprintln!("no test database: skipping the service test");
            return None;
        };
        let mut config = Config::from_lookup(|name| {
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.clone())
        })
        .expect("test config");
        // db:sqlite:begin
        config.database = config
            .database
            .with_default_sqlite_file(dir.path().join("test.db"));
        // db:sqlite:end
        config.default_files_dir = dir.path().join("files");
        config.default_key_file = dir.path().join("auth.key");
        change(&mut config);
        Some((Self::new(config, None), dir))
    }
}
