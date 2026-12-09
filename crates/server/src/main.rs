//! The starter's composition root. In order:
//!
//!   config -> telemetry -> database (runs migrations) -> identity (+ the
//!   bootstrap admin) -> file storage -> notes and files applications ->
//!   outbox dispatchers -> router
//!   (the app; with `--kind site`, also the public site, each on its own
//!   host) -> serve -> graceful shutdown.
//!
//! Constructor injection, nothing clever: every adapter is chosen here, once,
//! and nothing below `main` knows which database is running.
mod config;
// kind:site:begin
mod contact;
// kind:site:end

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::Router;
use files::{
    app::query::FilesReadModel,
    domain::FileRepository,
    ports::{events::RemoveUnusedContent, http::FilesHttpConfig},
};
use identity::{
    adapters::crypto::{
        Argon2Hasher, EdDsaSigner, EdDsaVerifier, OsRandom, SystemClock as IdentityClock,
    },
    app::{BootstrapAdmin, Identity, TokenConfig},
    domain::{RefreshStore, UserStore},
};
use kit::{
    db::{self, Db, DbHealth},
    email::{self, MailerHealth},
    files::LinkSigner,
    health::{self, Health},
    messaging::{EventHandler, RetryPolicy},
    outbox::{self, OutboxStore},
    storage::{self, StorageHealth},
    telemetry,
    web::{self, WebConfig},
};
use notes::{
    adapters::SystemClock,
    app::{Application, query::NotesReadModel},
    domain::NoteRepository,
    ports::{events::LogNoteActivity, http::auth::JwtAuthenticator},
};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::config::{BootstrapAdminConfig, Config, SERVICE};
// kind:site:begin
use site::{
    adapters::LogContactSender,
    app::{ContactSender, SendContactMessage},
    ports::{
        hosts::by_host,
        http::{SiteConfig, app_robots, routers as site_routers, site_api, stylesheet_from_vite},
    },
};
// kind:site:end

/// The built frontend (`web/dist`, hub-frontend skill). Release builds embed
/// it; debug builds read it from disk on each request, so a `pnpm build`
/// shows up without recompiling. `build.rs` creates the folder if missing.
#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/dist"]
struct WebAssets;

/// How long shutdown waits for event handlers to finish what they hold.
const DRAIN: Duration = Duration::from_secs(10);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut config = Config::from_env().map_err(anyhow::Error::msg)?;
    let telemetry = telemetry::init(&config.telemetry).map_err(anyhow::Error::from_boxed)?;

    // --- Database: one match on the backend builds every adapter ------------
    let db = db::connect(&config.database)
        .await
        .map_err(anyhow::Error::from_boxed)?;
    db.observe(&telemetry);
    let wake = Arc::new(Notify::new());
    let adapters = Adapters::new(&db, &wake);

    // --- Identity ------------------------------------------------------------
    let bootstrap = config.bootstrap_admin.take();
    let auth = build_identity(&config, &adapters, bootstrap).await?;

    // --- File storage: S3 when S3_BUCKET is set, else ./data/files. One client,
    // created here and shared by everything that stores files.
    let storage = storage::connect(config.s3.clone(), &config.default_files_dir)?;

    // --- Contexts ------------------------------------------------------------
    let contexts = Contexts::new(&config, &adapters, &auth, storage.clone());

    // --- Event handlers: durable delivery from the outbox ---------------------
    let handlers: Vec<Arc<dyn EventHandler>> = vec![
        Arc::new(LogNoteActivity),
        Arc::new(RemoveUnusedContent::new(contexts.files.clone())),
    ];
    let cancel = CancellationToken::new();
    let dispatchers = outbox::spawn_dispatchers(
        adapters.outbox.clone(),
        handlers,
        RetryPolicy::default(),
        wake,
        Duration::from_secs(5),
        cancel.clone(),
    );

    // --- Other connections: not used by the contexts yet, ready for the next one
    let mailer = email::connect(config.smtp_url.as_deref(), config.mail_from.as_deref())
        .map_err(anyhow::Error::msg)?;
    let health = Arc::new(Health::new(
        SERVICE,
        env!("CARGO_PKG_VERSION"),
        vec![
            Arc::new(DbHealth(db.clone())), // critical
            Arc::new(StorageHealth(storage)),
            Arc::new(MailerHealth(mailer.clone())),
        ],
    ));

    let operations = operations_router(&config, &telemetry, health.clone());
    let router = app_router(&config, operations.clone(), contexts, auth);
    // kind:site:begin
    let router = if let Some(hosts) = &config.hosts {
        let sender: Arc<dyn ContactSender> = match &config.contact_to {
            Some(to) => Arc::new(contact::MailContactSender::new(mailer, to)?),
            None => Arc::new(LogContactSender::new()),
        };
        let site = site_routers::<WebAssets>(
            SiteConfig::new(
                hosts.clone(),
                config
                    .site_stylesheet
                    .clone()
                    .or_else(|| stylesheet_from_vite::<WebAssets>("src/site.css")),
            ),
            SendContactMessage::new(sender),
        )?;
        // The rate limit on the forms only: a page load is many requests.
        let site = site
            .pages
            .merge(config.rate_limit.layer(site.forms))
            .merge(health::router(health));
        let app = router.merge(config.rate_limit.layer(site_api(hosts)));
        by_host(hosts.clone(), site, app, operations)
    } else {
        tracing::warn!("SITE_URL and APP_URL are not set; serving only the app, on every host");
        drop(mailer);
        router
    };
    // kind:site:end
    let router = telemetry::http_layer(router); // LAST: wraps everything, 404s included

    // --- Serve -------------------------------------------------------------------
    let listener = tokio::net::TcpListener::bind(config.http_addr).await?;
    tracing::info!(addr = %config.http_addr, version = env!("CARGO_PKG_VERSION"), "listening");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    // --- Graceful shutdown: requests are done; drain handlers, close the pool --
    cancel.cancel();
    if tokio::time::timeout(DRAIN, dispatchers.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            "event handlers did not finish in time; undelivered events stay in the outbox"
        );
    }
    // Closing the pool lets SQLite checkpoint its WAL into the main file.
    db.close().await;
    tracing::info!("shut down cleanly");
    telemetry.shutdown();
    Ok(())
}

/// The identity context and the two token checkers built from its key.
struct Auth {
    identity: Arc<Identity>,
    /// For the contexts' HTTP ports. Each context has its own copy of the
    /// extractor (contexts share no code); one public key serves both.
    authenticator: JwtAuthenticator,
    files_authenticator: files::ports::http::auth::JwtAuthenticator,
    /// For identity's own `GET /api/me`.
    verifier: EdDsaVerifier,
    /// The token-signing key's bytes, from which other signing keys are
    /// derived (signed file links), so they need no secret of their own.
    link_secret: Vec<u8>,
}

async fn build_identity(
    config: &Config,
    adapters: &Adapters,
    bootstrap: Option<BootstrapAdminConfig>,
) -> anyhow::Result<Auth> {
    if !config.auth_issuer_set {
        tracing::warn!(issuer = %config.auth_issuer, "AUTH_ISSUER is not set; using a localhost issuer");
    }
    let signer = match &config.auth_signing_key_pem {
        Some(pem) => {
            EdDsaSigner::from_private_key_pem(pem, &config.auth_issuer, &config.auth_audience)
        }
        None => EdDsaSigner::load_or_generate(
            &config.default_key_file,
            &config.auth_issuer,
            &config.auth_audience,
        ),
    }
    .map_err(|e| anyhow::anyhow!("AUTH_SIGNING_KEY_PEM or the key file is not usable: {e}"))?;
    let link_secret = match &config.auth_signing_key_pem {
        Some(pem) => pem.as_bytes().to_vec(),
        None => std::fs::read(&config.default_key_file)?,
    };
    // APIs get the PUBLIC key only: they verify tokens, never mint them.
    let authenticator = JwtAuthenticator::new(
        signer.public_key_pem().as_bytes(),
        &config.auth_issuer,
        &config.auth_audience,
    )?;
    let files_authenticator = files::ports::http::auth::JwtAuthenticator::new(
        signer.public_key_pem().as_bytes(),
        &config.auth_issuer,
        &config.auth_audience,
    )?;
    let verifier = signer.verifier().map_err(anyhow::Error::from_boxed)?;
    let identity = Arc::new(Identity::new(
        adapters.users.clone(),
        adapters.refresh.clone(),
        Arc::new(Argon2Hasher),
        Arc::new(signer),
        Arc::new(IdentityClock),
        Arc::new(OsRandom),
        TokenConfig::default(),
    ));
    if let Some(admin) = bootstrap {
        identity
            .bootstrap_admin(BootstrapAdmin {
                email: admin.email,
                password: admin.password,
                locale: config.default_locale.clone(),
            })
            .await?;
    }
    Ok(Auth {
        identity,
        authenticator,
        files_authenticator,
        verifier,
        link_secret,
    })
}

/// `/health`, `/healthz` and (unless disabled) `/metrics`: answered on
/// every host.
fn operations_router(
    config: &Config,
    telemetry: &Arc<telemetry::Telemetry>,
    health: Arc<Health>,
) -> Router {
    let mut router = health::router(health);
    if config.metrics_enabled {
        router = router.merge(telemetry::metrics_router(
            telemetry.clone(),
            config.metrics_token.clone(),
        ));
    }
    router
}

/// The contexts' applications, and what their HTTP ports need besides.
struct Contexts {
    notes: Arc<Application>,
    files: Arc<files::app::Application>,
    files_http: FilesHttpConfig,
}

impl Contexts {
    fn new(
        config: &Config,
        adapters: &Adapters,
        auth: &Auth,
        storage: Arc<dyn storage::FileStorage>,
    ) -> Self {
        Self {
            notes: Arc::new(Application::new(
                adapters.notes.clone(),
                adapters.notes_read.clone(),
                Arc::new(SystemClock),
            )),
            files: Arc::new(files::app::Application::new(
                adapters.files.clone(),
                adapters.files_read.clone(),
                storage,
                Arc::new(files::adapters::SystemClock),
            )),
            files_http: FilesHttpConfig::new(
                LinkSigner::derive(&auth.link_secret, "files"),
                config.upload_max_bytes,
            ),
        }
    }
}

/// The app: every context's JSON API, OAuth, operations and the embedded
/// frontend as the fallback.
fn app_router(config: &Config, operations: Router, contexts: Contexts, auth: Auth) -> Router {
    // Every context's JSON API under /api; the OAuth endpoints at /oauth/*
    // under the strict auth limit as well as the general one.
    let api = Router::new()
        .nest(
            "/api",
            notes::ports::http::router(contexts.notes, Arc::new(auth.authenticator))
                .merge(files::ports::http::router(
                    contexts.files,
                    Arc::new(auth.files_authenticator),
                    contexts.files_http,
                ))
                .merge(identity::ports::http::api_router(
                    auth.identity.clone(),
                    Arc::new(auth.verifier),
                )),
        )
        .merge(
            config
                .auth_rate_limit
                .layer(identity::ports::http::router(auth.identity)),
        );
    // The general limit covers the API, not health probes, metrics or the
    // frontend's files (one page load is a couple of dozen requests).
    let router = config.rate_limit.layer(api).merge(operations);
    // kind:site:begin
    // The app is never for search engines (its index.html says noindex too).
    let router = router.merge(app_robots());
    // kind:site:end
    web::attach::<WebAssets>(router, WebConfig::default())
}

/// Every adapter, for the backend `DATABASE_URL` chose. One arm per backend,
/// each between `db:<backend>` markers (`scripts/prune.sh`).
struct Adapters {
    users: Arc<dyn UserStore>,
    refresh: Arc<dyn RefreshStore>,
    notes: Arc<dyn NoteRepository>,
    notes_read: Arc<dyn NotesReadModel>,
    files: Arc<dyn FileRepository>,
    files_read: Arc<dyn FilesReadModel>,
    outbox: Arc<dyn OutboxStore>,
}

impl Adapters {
    fn new(db: &Db, wake: &Arc<Notify>) -> Self {
        match db {
            // db:sqlite:begin
            Db::Sqlite(pool) => {
                use files::adapters::sqlite::SqliteFiles;
                use identity::adapters::sqlite::SqliteIdentityStore;
                use notes::adapters::sqlite::SqliteNotes;
                let identity = Arc::new(SqliteIdentityStore::new(pool.clone()));
                let notes = Arc::new(SqliteNotes::new(pool.clone(), wake.clone()));
                let files = Arc::new(SqliteFiles::new(pool.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    outbox: Arc::new(outbox::SqliteOutbox(pool.clone())),
                }
            }
            // db:sqlite:end
            // db:postgres:begin
            Db::Postgres(pool) => {
                use files::adapters::postgres::PgFiles;
                use identity::adapters::postgres::PgIdentityStore;
                use notes::adapters::postgres::PgNotes;
                let identity = Arc::new(PgIdentityStore::new(pool.clone()));
                let notes = Arc::new(PgNotes::new(pool.clone(), wake.clone()));
                let files = Arc::new(PgFiles::new(pool.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    outbox: Arc::new(outbox::PgOutbox(pool.clone())),
                }
            }
            // db:postgres:end
            // db:libsql:begin
            Db::Libsql(database) => {
                use files::adapters::libsql::LibsqlFiles;
                use identity::adapters::libsql::LibsqlIdentityStore;
                use notes::adapters::libsql::LibsqlNotes;
                // One set of connections for the whole app; identity cannot
                // depend on kit, so it gets the same connections in its own pool.
                let identity = Arc::new(LibsqlIdentityStore::new(
                    identity::adapters::libsql_pool::LibsqlPool::from_connections(
                        database.connections(),
                    ),
                ));
                let notes = Arc::new(LibsqlNotes::new(database.clone(), wake.clone()));
                let files = Arc::new(LibsqlFiles::new(database.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    outbox: Arc::new(outbox::LibsqlOutbox(database.clone())),
                }
            } // db:libsql:end
        }
    }
}

async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("shutdown signal received; finishing in-flight requests");
}
