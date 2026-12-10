//! The `http` unit: one router for every host (the app; with `--kind site`,
//! also the public site, each on its own host), served until shutdown.
use std::{net::SocketAddr, sync::Arc};

use axum::Router;
use common::{
    db::DbHealth,
    email::MailerHealth,
    files::LinkSigner,
    health::{self, Health},
    storage::StorageHealth,
    telemetry,
    web::{self, WebConfig},
};
use port::http::file::FileHttpConfig;
// kind:site:begin
use adapter::contact::{LogContactSender, MailContactSender};
use app::command::{ContactSender, SendContactMessage};
use port::site::{
    host::by_host,
    page::{SiteConfig, app_robots, routers as site_routers, site_api, stylesheet_from_vite},
};
// kind:site:end

use crate::{config::SERVICE, service::Service};

/// The built frontend (`web/dist`, hub-frontend skill). Release builds embed
/// it; debug builds read it from disk on each request, so a `pnpm build`
/// shows up without recompiling. `build.rs` creates the folder if missing.
#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/dist"]
pub struct WebAssets;

/// Serve until `shutdown` resolves, then let in-flight requests finish.
pub async fn serve(
    service: &Service,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let router = router(service).await?;
    let addr = service.config().http_addr;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, version = env!("CARGO_PKG_VERSION"), "listening");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await?;
    Ok(())
}

/// Every route this process answers.
pub async fn router(service: &Service) -> anyhow::Result<Router> {
    let health = Arc::new(Health::new(
        SERVICE,
        env!("CARGO_PKG_VERSION"),
        vec![
            Arc::new(DbHealth(service.db().await?.clone())), // critical
            Arc::new(StorageHealth(service.storage().await?.clone())),
            Arc::new(MailerHealth(service.mailer().await?.clone())),
        ],
    ));
    let operations = operations_router(service, health.clone());
    let router = app_router(service, operations.clone()).await?;
    // kind:site:begin
    let config = service.config();
    let router = if let Some(hosts) = &config.hosts {
        let mailer = service.mailer().await?.clone();
        let sender: Arc<dyn ContactSender> = match &config.contact_to {
            Some(to) => Arc::new(MailContactSender::new(mailer, to)?),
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
        router
    };
    // kind:site:end
    Ok(telemetry::http_layer(router)) // LAST: wraps everything, 404s included
}

/// `/health`, `/healthz` and (unless disabled) `/metrics`: answered on
/// every host.
fn operations_router(service: &Service, health: Arc<Health>) -> Router {
    let config = service.config();
    let mut router = health::router(health);
    if config.metrics_enabled
        && let Some(telemetry) = service.telemetry()
    {
        router = router.merge(telemetry::metrics_router(
            telemetry.clone(),
            config.metrics_token.clone(),
        ));
    }
    router
}

/// The app: the JSON API, OAuth, operations and the embedded frontend as
/// the fallback.
async fn app_router(service: &Service, operations: Router) -> anyhow::Result<Router> {
    let config = service.config();
    let auth = service.auth().await?;
    let files = FileHttpConfig::new(
        LinkSigner::derive(&auth.link_secret, "files"),
        config.upload_max_bytes,
    );
    // The JSON API under /api; the OAuth endpoints at /oauth/* under the
    // strict auth limit as well as the general one.
    let api = Router::new()
        .nest(
            "/api",
            port::http::router(
                service.app().await?.clone(),
                auth.identity.clone(),
                auth.authenticator.clone(),
                files,
            ),
        )
        .merge(
            config
                .auth_rate_limit
                .layer(port::http::identity::oauth_router(auth.identity.clone())),
        );
    // The general limit covers the API, not health probes, metrics or the
    // frontend's files (one page load is a couple of dozen requests).
    let router = config.rate_limit.layer(api).merge(operations);
    // kind:site:begin
    // The app is never for search engines (its index.html says noindex too).
    let router = router.merge(app_robots());
    // kind:site:end
    Ok(web::attach::<WebAssets>(router, WebConfig::default()))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt as _;

    use super::*;

    async fn status(router: &Router, uri: &str) -> StatusCode {
        router
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn the_whole_service_answers_over_http() {
        let Some((service, _dir)) = Service::for_test() else {
            return;
        };
        let router = router(&service).await.unwrap();
        assert_eq!(status(&router, "/healthz").await, StatusCode::NO_CONTENT);
        assert_eq!(status(&router, "/health").await, StatusCode::OK);
        assert_eq!(
            status(&router, "/api/notes").await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(status(&router, "/api/me").await, StatusCode::UNAUTHORIZED);
        service.close().await;
    }

    #[tokio::test]
    async fn the_event_unit_builds_without_identity() {
        let Some((service, _dir)) = Service::for_test() else {
            return;
        };
        let cancel = tokio_util::sync::CancellationToken::new();
        let dispatchers = crate::event::spawn(&service, cancel.clone()).await.unwrap();
        cancel.cancel();
        dispatchers.close();
        dispatchers.wait().await;
        service.close().await;
    }
}
