//! The `http` unit: one router for every host (the app; with `--kind site`,
//! also the public site, each on its own host), served until shutdown.
use std::{net::SocketAddr, sync::Arc};

use axum::Router;
use common::{
    file::LinkSigner,
    health::{self, Health},
    telemetry,
    web::{self, WebConfig},
};
use port::http::file::FileHttpConfig;

use crate::{
    db::DbHealth,
    health::{MailerHealth, StorageHealth},
};
// kind:site:begin
use app::command::SendContactMessage;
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
        let site = site_routers::<WebAssets>(
            SiteConfig::new(
                hosts.clone(),
                config
                    .site_stylesheet
                    .clone()
                    .or_else(|| stylesheet_from_vite::<WebAssets>("src/site.css")),
            ),
            SendContactMessage::new(mailer, config.contact_to.clone()),
        )?;
        // The rate limits on the forms only: a page load is many requests.
        // A form is a write nobody signs in for: the strict limit too.
        let forms = config.public_write_rate_limit.layer(site.forms);
        let site = site
            .pages
            .merge(config.rate_limit.layer(forms))
            .merge(health::router(health));
        let app = router.merge(config.rate_limit.layer(site_api(hosts)));
        // Each host's router names its own route: the host switch is a
        // fallback, so the outer layer cannot see which route matched.
        by_host(
            hosts.clone(),
            telemetry::route_layer(site),
            telemetry::route_layer(app),
            telemetry::route_layer(operations),
        )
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
    let app = service.app().await?;
    service.bootstrap_admin().await?;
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
                app.clone(),
                auth.authenticator.clone(),
                files,
                &config.public_write_rate_limit,
            ),
        )
        .merge(
            config
                .auth_rate_limit
                .layer(port::http::identity::oauth_router(app.clone())),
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
    use app::command::{CreateUser, PasswordGrant};
    use axum::{
        body::Body,
        http::{Request, StatusCode, header},
    };
    use common::{jsonapi::MEDIA_TYPE, rate_limit::RateLimit};
    use domain::{
        UserId,
        identity::{Email, Locale, PlainPassword, RoleName},
    };
    use http_body_util::BodyExt as _;
    use tower::ServiceExt as _;

    // kind:site:begin
    use port::site::host::Hosts;
    // kind:site:end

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

    /// No CDN may keep for everyone what one person was answered.
    #[tokio::test]
    async fn an_api_answer_is_never_stored() {
        let Some((service, _dir)) = Service::for_test() else {
            return;
        };
        let router = router(&service).await.unwrap();
        let bearer = bearer(&service).await;
        for path in ["/api/me", "/api/notes"] {
            let request = Request::get(path)
                .header(header::AUTHORIZATION, &bearer)
                .body(Body::empty())
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let cache = &response.headers()[header::CACHE_CONTROL];
            assert_eq!(cache, "private, no-store", "{path}");
        }
        service.close().await;
    }

    // kind:site:begin
    /// The contact form is a write nobody signs in for.
    #[tokio::test]
    async fn the_contact_form_is_under_the_strict_limit_and_its_page_is_not() {
        let settings = |config: &mut crate::config::Config| {
            config.hosts =
                Some(Hosts::new("https://example.org", "https://app.example.org").unwrap());
            config.public_write_rate_limit = RateLimit::new(2, None).unwrap();
        };
        let Some((service, _dir)) = Service::for_test_with(settings) else {
            return;
        };
        let router = router(&service).await.unwrap();
        let contact = |method: &str| {
            let request = Request::builder()
                .method(method)
                .uri("/contacto")
                .header(header::HOST, "example.org")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(
                    "token=&name=Ana&email=ana%40example.es&message=Hola",
                ))
                .unwrap();
            let router = router.clone();
            async move { router.oneshot(request).await.unwrap().status() }
        };
        // No valid token: shown again, and counted all the same.
        assert_eq!(contact("POST").await, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(contact("POST").await, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(contact("POST").await, StatusCode::TOO_MANY_REQUESTS);
        for _ in 0..5 {
            assert_eq!(contact("GET").await, StatusCode::OK);
        }
        service.close().await;
    }
    // kind:site:end

    /// A member, signed in: the value of their `Authorization` header.
    async fn bearer(service: &Service) -> String {
        const PASSWORD: &str = "correct horse battery staple";
        let app = service.app().await.unwrap();
        let email = format!("{}@starter.test", UserId::generate());
        let user = CreateUser {
            id: UserId::generate(),
            email: Email::parse(&email).unwrap(),
            locale: Locale::parse("es").unwrap(),
            password: PlainPassword::parse(PASSWORD.into()).unwrap(),
            roles: vec![RoleName::parse("member").unwrap()],
        };
        app.command.create_user.handle(user).await.unwrap();
        let grant = PasswordGrant {
            username: email,
            password: PASSWORD.into(),
        };
        let pair = app.command.password_grant.handle(grant).await.unwrap();
        format!("Bearer {}", pair.access_token)
    }

    /// Whichever layer refuses, a client reads the same document.
    #[tokio::test]
    async fn every_refusal_is_a_json_api_error_document() {
        let limit = |config: &mut crate::config::Config| {
            config.rate_limit = RateLimit::new(8, None).unwrap();
        };
        let Some((service, _dir)) = Service::for_test_with(limit) else {
            return;
        };
        let router = router(&service).await.unwrap();
        let bearer = bearer(&service).await;
        let note = format!("/api/notes/note_{}", "2".repeat(22));
        let big = "x".repeat(3 * 1024 * 1024);
        let extension = format!("{MEDIA_TYPE}; ext=\"https://jsonapi.org/ext/atomic\"");
        // (method, path, signed in, Accept, Content-Type, body) -> (status, code)
        let get = |path, signed_in, accept| ("GET", path, signed_in, accept, "", "");
        let post = |kind, body| ("POST", "/api/notes", true, "*/*", kind, body);
        for ((method, path, signed_in, accept, kind, body), status, code) in [
            (get("/api/notes", false, "*/*"), 401, "unauthenticated"),
            (get("/api/nothing", true, "*/*"), 404, "not-found"),
            (get(&note, true, "*/*"), 404, "note-not-found"),
            (get("/api/notes", true, &extension), 406, "not-acceptable"),
            (
                get("/api/notes?include=owner", true, "*/*"),
                400,
                "invalid-request",
            ),
            (
                ("PUT", note.as_str(), true, "*/*", MEDIA_TYPE, "{}"),
                405,
                "method-not-allowed",
            ),
            (
                post("application/json", "{}"),
                415,
                "unsupported-media-type",
            ),
            (post(MEDIA_TYPE, &big), 413, "request-too-large"),
            (post(MEDIA_TYPE, "{"), 400, "invalid-request"),
            // The ninth one the limit counts (an unknown route is not one).
            (get("/api/notes", true, "*/*"), 429, "rate-limited"),
        ] {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::ACCEPT, accept);
            if signed_in {
                request = request.header(header::AUTHORIZATION, &bearer);
            }
            if !kind.is_empty() {
                request = request.header(header::CONTENT_TYPE, kind);
            }
            let request = request.body(Body::from(body.to_owned())).unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status().as_u16(), status, "{method} {path} {code}");
            let headers = response.headers();
            assert_eq!(headers[header::CONTENT_TYPE], MEDIA_TYPE, "{code}");
            assert_eq!(
                headers[header::CACHE_CONTROL],
                "private, no-store",
                "{code}"
            );
            if status == 405 {
                assert!(response.headers().contains_key(header::ALLOW));
            }
            let body = response.into_body().collect().await.unwrap().to_bytes();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["errors"][0]["code"], code);
            assert_eq!(body["errors"][0]["status"], status.to_string());
        }
        service.close().await;
    }

    #[tokio::test]
    async fn the_event_unit_builds_without_the_router() {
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
