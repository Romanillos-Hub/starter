//! The site through HTTP, as the server wires it: two hosts behind one
//! router, the site's pages and files, the app host's robots, health on any
//! host, and the contact form with its bot checks.
use std::{sync::Arc, time::Duration};

use adapter::mailer::MailerMemory;
use app::{command::SendContactMessage, mailer::EmailAddress};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
    routing::get,
};
use http_body_util::BodyExt as _;
use port::site::{
    host::{Hosts, by_host},
    page::{SiteConfig, app_robots, routers, site_api, stylesheet_from_vite},
};
use tower::ServiceExt as _;

#[derive(rust_embed::RustEmbed)]
#[folder = "tests/it/fixture/site"]
struct Assets;

const SITE: &str = "example.org";
const APP: &str = "app.example.org";

struct Server {
    router: Router,
    mailer: Arc<MailerMemory>,
}

fn server_with(mailer: MailerMemory, min_age: Duration) -> Server {
    let hosts = Hosts::new("https://example.org", "https://app.example.org").unwrap();
    let mailer = Arc::new(mailer);
    let mut config = SiteConfig::new(
        hosts.clone(),
        stylesheet_from_vite::<Assets>("src/site.css"),
    );
    config.contact_min_age = min_age;
    let site = routers::<Assets>(
        config,
        SendContactMessage::new(mailer.clone(), EmailAddress::parse("hola@example.org").ok()),
    )
    .unwrap();
    let health = Router::new().route("/healthz", get(|| async { StatusCode::NO_CONTENT }));
    let app = Router::new()
        .route("/", get(|| async { "the app" }))
        .merge(app_robots())
        .merge(site_api(&hosts))
        .merge(health.clone());
    let router = by_host(
        hosts,
        site.pages.merge(site.forms).merge(health.clone()),
        app,
        health,
    );
    Server { router, mailer }
}

fn server() -> Server {
    server_with(MailerMemory::default(), Duration::ZERO)
}

async fn get_from(router: &Router, host: &str, path: &str) -> Response {
    let request = Request::get(path)
        .header(header::HOST, host)
        .body(Body::empty())
        .unwrap();
    router.clone().oneshot(request).await.unwrap()
}

async fn post_form(router: &Router, path: &str, form: &str) -> Response {
    let request = Request::post(path)
        .header(header::HOST, SITE)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(form.to_owned()))
        .unwrap();
    router.clone().oneshot(request).await.unwrap()
}

async fn body(response: Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn header_of(response: &Response, name: header::HeaderName) -> &str {
    response
        .headers()
        .get(name)
        .map_or("", |v| v.to_str().unwrap())
}

// --- Hosts ---------------------------------------------------------------------

#[tokio::test]
async fn each_host_gets_its_own_part() {
    let s = server();
    let site = get_from(&s.router, SITE, "/").await;
    assert_eq!(site.status(), StatusCode::OK);
    assert!(body(site).await.contains("<html lang=\"es\">"));
    assert_eq!(body(get_from(&s.router, APP, "/").await).await, "the app");
}

#[tokio::test]
async fn host_names_are_case_and_default_port_insensitive() {
    let s = server();
    assert_eq!(
        body(get_from(&s.router, "APP.Example.org:443", "/").await).await,
        "the app"
    );
}

#[tokio::test]
async fn www_redirects_permanently_to_the_same_page_on_the_site() {
    let s = server();
    let response = get_from(&s.router, "www.example.org", "/privacidad?ref=x").await;
    assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
    assert_eq!(
        header_of(&response, header::LOCATION),
        "https://example.org/privacidad?ref=x"
    );
}

#[tokio::test]
async fn an_unknown_host_reaches_health_only() {
    let s = server();
    let health = get_from(&s.router, "my-app.b-cdn.net", "/healthz").await;
    assert_eq!(health.status(), StatusCode::NO_CONTENT);
    let page = get_from(&s.router, "my-app.b-cdn.net", "/").await;
    assert_eq!(page.status(), StatusCode::MISDIRECTED_REQUEST);
    let none = Request::get("/").body(Body::empty()).unwrap();
    let response = s.router.clone().oneshot(none).await.unwrap();
    assert_eq!(response.status(), StatusCode::MISDIRECTED_REQUEST);
}

// --- Pages -----------------------------------------------------------------------

#[tokio::test]
async fn a_page_is_indexable_html_with_its_metadata() {
    let s = server();
    let response = get_from(&s.router, SITE, "/privacidad").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, header::CACHE_CONTROL),
        "public, max-age=300"
    );
    let html = body(response).await;
    for expected in [
        "<title>Privacidad · Starter</title>",
        "<link rel=\"canonical\" href=\"https://example.org/privacidad\">",
        "<link rel=\"alternate\" type=\"text/markdown\" href=\"/privacidad.md\">",
        "<link rel=\"stylesheet\" href=\"/assets/site-abc123.css\">",
        "\"@type\":\"Organization\"",
        "aria-current=\"page\"",
        "<h2>Formulario de contacto</h2>",
        "href=\"https://app.example.org/app?lang=es\"",
    ] {
        assert!(html.contains(expected), "missing {expected}");
    }
    assert!(!html.contains("noindex"));
}

#[tokio::test]
async fn every_site_response_carries_the_security_headers() {
    let s = server();
    for path in ["/", "/no-existe", "/robots.txt", "/contacto"] {
        let response = get_from(&s.router, SITE, path).await;
        let csp = header_of(&response, header::CONTENT_SECURITY_POLICY);
        assert!(csp.contains("script-src 'self'"), "{path}: {csp}");
        assert!(!csp.contains("unsafe-inline"), "{path}");
        assert_eq!(
            header_of(&response, header::X_CONTENT_TYPE_OPTIONS),
            "nosniff"
        );
    }
}

#[tokio::test]
async fn an_unknown_page_is_a_404_page_not_cached() {
    let s = server();
    let response = get_from(&s.router, SITE, "/no-existe").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-store");
    assert!(body(response).await.contains("No encuentro esta página"));
    // The home page is "/", never "/inicio" or "/" twice.
    assert_eq!(
        get_from(&s.router, SITE, "/inicio").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn each_page_has_a_markdown_copy_for_agents() {
    let s = server();
    let response = get_from(&s.router, SITE, "/privacidad.md").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(header_of(&response, header::CONTENT_TYPE).starts_with("text/markdown"));
    assert_eq!(
        header_of(&response, "x-robots-tag".try_into().unwrap()),
        "noindex"
    );
    let md = body(response).await;
    assert!(md.starts_with("# Privacidad\n\n> Qué datos recojo"));
    assert!(md.contains("## Formulario de contacto"));
    let home = body(get_from(&s.router, SITE, "/index.md").await).await;
    assert!(home.starts_with("# Inicio"));
    assert_eq!(
        get_from(&s.router, SITE, "/nada.md").await.status(),
        StatusCode::NOT_FOUND
    );
}

// --- Files for search engines -------------------------------------------------------

#[tokio::test]
async fn robots_welcome_crawlers_on_the_site_and_keep_them_out_of_the_app() {
    let s = server();
    let site = body(get_from(&s.router, SITE, "/robots.txt").await).await;
    assert!(site.contains("Allow: /"));
    assert!(site.contains("Sitemap: https://example.org/sitemap.xml"));
    let app = body(get_from(&s.router, APP, "/robots.txt").await).await;
    assert_eq!(app, "User-agent: *\nDisallow: /\n");
}

#[tokio::test]
async fn the_sitemap_lists_every_page_with_absolute_urls() {
    let s = server();
    let xml = body(get_from(&s.router, SITE, "/sitemap.xml").await).await;
    for loc in [
        "https://example.org/<",
        "https://example.org/privacidad<",
        "https://example.org/contacto<",
    ] {
        assert!(xml.contains(&format!("<loc>{loc}")), "missing {loc}");
    }
}

#[tokio::test]
async fn llms_txt_maps_the_markdown_copies() {
    let s = server();
    let text = body(get_from(&s.router, SITE, "/llms.txt").await).await;
    assert!(text.starts_with("# Starter\n\n> "));
    assert!(text.contains("- [Privacidad](https://example.org/privacidad.md): "));
}

#[tokio::test]
async fn hashed_assets_are_cached_forever_and_missing_ones_are_404() {
    let s = server();
    let css = get_from(&s.router, SITE, "/assets/site-abc123.css").await;
    assert_eq!(css.status(), StatusCode::OK);
    assert!(header_of(&css, header::CONTENT_TYPE).starts_with("text/css"));
    assert!(header_of(&css, header::CACHE_CONTROL).contains("immutable"));
    let missing = get_from(&s.router, SITE, "/assets/nope.js").await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(!body(missing).await.contains("<html"));
}

// --- Contact form -------------------------------------------------------------------

/// GET the form and read its token, as a browser would.
async fn form_token(router: &Router) -> String {
    let html = body(get_from(router, SITE, "/contacto").await).await;
    let start = html.find("name=\"token\" value=\"").unwrap() + 20;
    html[start..].split('"').next().unwrap().to_owned()
}

#[tokio::test]
async fn a_valid_message_is_delivered() {
    let s = server();
    let token = form_token(&s.router).await;
    let form = format!(
        "token={token}&name=Ana&email=ana%40example.es&message=Hola%2C+quiero+colaborar&website="
    );
    let response = post_form(&s.router, "/contacto", &form).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-store");
    assert!(body(response).await.contains("Mensaje enviado"));
    let sent = s.mailer.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to.address(), "hola@example.org");
    assert_eq!(sent[0].subject, "Mensaje de contacto de Ana");
    assert!(sent[0].text.contains("ana@example.es"));
    assert!(sent[0].text.contains("Hola, quiero colaborar"));
}

#[tokio::test]
async fn the_contact_page_is_never_cached() {
    let s = server();
    let response = get_from(&s.router, SITE, "/contacto").await;
    assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-store");
}

#[tokio::test]
async fn a_filled_honeypot_looks_sent_but_nothing_is_delivered() {
    let s = server();
    let token = form_token(&s.router).await;
    let form = format!(
        "token={token}&name=Bot&email=bot%40spam.es&message=Buy&website=https%3A%2F%2Fspam.es"
    );
    let response = post_form(&s.router, "/contacto", &form).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(body(response).await.contains("Mensaje enviado"));
    assert_eq!(s.mailer.sent(), Vec::new());
}

#[tokio::test]
async fn a_form_sent_too_fast_is_shown_again_with_what_was_written() {
    let s = server_with(MailerMemory::default(), Duration::from_secs(3));
    let token = form_token(&s.router).await;
    let form = format!("token={token}&name=Ana&email=ana%40example.es&message=Hola");
    let response = post_form(&s.router, "/contacto", &form).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let html = body(response).await;
    assert!(html.contains("muy rápido"));
    assert!(html.contains("value=\"ana@example.es\""));
    assert_eq!(s.mailer.sent(), Vec::new());
}

#[tokio::test]
async fn a_missing_or_forged_token_is_refused_and_the_form_kept() {
    let s = server();
    for token in ["", "1.abc", "99999999999.AAAA"] {
        let form = format!("token={token}&name=Ana&email=ana%40example.es&message=Hola");
        let response = post_form(&s.router, "/contacto", &form).await;
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{token}"
        );
        let html = body(response).await;
        assert!(html.contains("mucho rato abierta"), "{token}");
        assert!(html.contains(">Hola</textarea>"));
    }
    assert_eq!(s.mailer.sent(), Vec::new());
}

#[tokio::test]
async fn invalid_fields_are_marked_one_by_one() {
    let s = server();
    let token = form_token(&s.router).await;
    let form = format!("token={token}&name=&email=no-es-correo&message=Hola");
    let response = post_form(&s.router, "/contacto", &form).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let html = body(response).await;
    assert!(html.contains("id=\"name-error\""));
    assert!(html.contains("id=\"email-error\""));
    assert!(!html.contains("id=\"message-error\""));
    assert!(html.contains("aria-invalid=\"true\""));
}

#[tokio::test]
async fn what_people_write_is_escaped_when_shown_again() {
    let s = server();
    let token = form_token(&s.router).await;
    let form =
        format!("token={token}&name=%3Cscript%3Ealert(1)%3C%2Fscript%3E&email=x&message=%3Cb%3E");
    let html = body(post_form(&s.router, "/contacto", &form).await).await;
    assert!(!html.contains("<script>alert(1)"));
    assert!(html.contains("&#60;script&#62;") || html.contains("&lt;script&gt;"));
}

#[tokio::test]
async fn a_delivery_failure_says_so_and_keeps_the_message() {
    let s = server_with(MailerMemory::failing(), Duration::ZERO);
    let token = form_token(&s.router).await;
    let form = format!("token={token}&name=Ana&email=ana%40example.es&message=Hola+de+nuevo");
    let response = post_form(&s.router, "/contacto", &form).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let html = body(response).await;
    assert!(html.contains("No he podido enviar tu mensaje"));
    assert!(html.contains(">Hola de nuevo</textarea>"));
}

#[tokio::test]
async fn the_app_host_tells_the_app_where_the_site_is() {
    let server = server();
    let response = get_from(&server.router, "app.example.org", "/api/site").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        "application/vnd.api+json"
    );
    assert_eq!(
        body(response).await,
        r#"{"data":{"type":"sites","id":"site","attributes":{"url":"https://example.org"}}}"#
    );
}

#[tokio::test]
async fn every_content_page_has_its_title_as_its_one_heading() {
    let server = server();
    for (path, title) in [
        ("/sobre", "Sobre esta web"),
        ("/aviso-legal", "Aviso legal"),
    ] {
        let html = body(get_from(&server.router, "example.org", path).await).await;
        assert!(html.contains(&format!("<h1>{title}</h1>")), "{path}");
        assert_eq!(html.matches("<h1").count(), 1, "{path}");
    }
}
