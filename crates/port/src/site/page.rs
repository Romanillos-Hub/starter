//! The public site over HTTP: pages rendered on the server from
//! `content/*.md` and `templates/`, the files search engines and AI agents
//! read, and the contact form. No JavaScript is needed for any of it.
//!
//! ```ignore
//! let site = port::site::page::routers::<WebAssets>(config, send_contact)?;
//! let site_router = site.pages.merge(rate_limit.layer(site.forms)).merge(health);
//! ```
use std::{
    fmt::Write as _,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use askama::Template;
use axum::{
    Form, Router,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use rust_embed::RustEmbed;
use serde::Deserialize;
use sha2::Sha256;

use app::command::SendContactMessage;
use common::jsonapi::{self, Document, Resource, ResourceType};
use domain::contact::{ContactError, ContactMessage};

use super::{
    content::{self, Page, Place},
    host::Hosts,
};

/// The contact form's path. Spanish, like the content; rename it with it.
pub const CONTACT_PATH: &str = "/contacto";
/// Pages may be kept by a CDN this long (seconds). A content change is a
/// deploy, so five minutes is the longest anyone sees an old page.
const PAGE_CACHE: &str = "public, max-age=300";

pub struct SiteConfig {
    pub hosts: Hosts,
    /// The stylesheet's URL (`/assets/site-<hash>.css`), from
    /// [`stylesheet_from_vite`]. `None` renders unstyled pages.
    pub stylesheet: Option<String>,
    /// A form sent sooner than this after the page was rendered was not
    /// filled in by a person. Three seconds in production; zero in tests.
    pub contact_min_age: Duration,
    /// Extra sources for the Content-Security-Policy, e.g.
    /// `("script-src", "https://js.stripe.com")`. Exact origins only.
    pub csp_allow: Vec<(String, String)>,
}

impl SiteConfig {
    pub fn new(hosts: Hosts, stylesheet: Option<String>) -> Self {
        Self {
            hosts,
            stylesheet,
            contact_min_age: Duration::from_secs(3),
            csp_allow: Vec::new(),
        }
    }
}

/// The site's routes, in two parts so the server can put its rate limit on
/// the forms only (a page load is a few requests; a form is one).
pub struct SiteRouters {
    pub pages: Router,
    pub forms: Router,
}

/// A form older than this is refused and shown again with a fresh token.
const CONTACT_MAX_AGE: Duration = Duration::from_hours(4);

struct SiteState {
    hosts: Hosts,
    stylesheet: Option<String>,
    pages: Vec<Page>,
    send_contact: SendContactMessage,
    guard: FormGuard,
    contact_min_age: Duration,
    assets: fn(&str) -> Option<rust_embed::EmbeddedFile>,
}

type Shared = Arc<SiteState>;

/// Build the site. Fails if a content page does not parse (the tests catch
/// that first).
pub fn routers<E: RustEmbed + 'static>(
    config: SiteConfig,
    send_contact: SendContactMessage,
) -> Result<SiteRouters, content::ContentError> {
    let pages = content::load(content::PAGES)?;
    let csp = HeaderValue::from_str(&content_security_policy(&config.csp_allow))
        .expect("CSP sources are plain ASCII");
    let state = Arc::new(SiteState {
        hosts: config.hosts,
        stylesheet: config.stylesheet,
        pages,
        send_contact,
        guard: FormGuard::random(),
        contact_min_age: config.contact_min_age,
        assets: E::get,
    });
    let headers = middleware::from_fn_with_state(csp, security_headers);
    let pages = Router::new()
        .route("/", get(home))
        .route(CONTACT_PATH, get(contact_form))
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .route("/llms.txt", get(llms))
        .route("/favicon.svg", get(favicon))
        .route("/assets/{*file}", get(asset))
        .route("/{slug}", get(page))
        .fallback(not_found)
        .with_state(state.clone())
        .layer(headers.clone());
    let forms = Router::new()
        .route(CONTACT_PATH, axum::routing::post(contact_send))
        .with_state(state)
        .layer(headers);
    Ok(SiteRouters { pages, forms })
}

/// For the APP host: keeps the whole app out of search engines.
pub fn app_robots() -> Router {
    Router::new().route(
        "/robots.txt",
        get(|| async { text("text/plain", "User-agent: *\nDisallow: /\n".into()) }),
    )
}

const SITES: ResourceType = ResourceType {
    name: "sites",
    read_only: &[],
};

/// The attributes of `SiteResource`.
#[derive(serde::Serialize)]
struct SiteAttributes {
    url: String,
}

/// `GET /api/site` for the app (`api/openapi/site.yaml`): the site's
/// address, so the app can link back to it (the login's brand). There
/// is one site, so its id is a word. Merge it into
/// the app host's router. A project without a site has no such route, and the
/// app's `/api` fallback answers `404 not-found`, which the app reads as "no
/// site".
pub fn site_api(hosts: &Hosts) -> Router {
    let url = hosts.site_url().to_string();
    jsonapi::layer(Router::new().route(
        "/api/site",
        get(move || {
            let site = Resource::new(&SITES, "site", SiteAttributes { url: url.clone() });
            async move {
                (
                    [(header::CACHE_CONTROL, "public, max-age=300")],
                    Document::new(site),
                )
            }
        }),
    ))
}

/// The URL of a stylesheet Vite built, read from its manifest
/// (`build.manifest: true`): `stylesheet_from_vite::<WebAssets>("src/site.css")`.
pub fn stylesheet_from_vite<E: RustEmbed>(entry: &str) -> Option<String> {
    let manifest = E::get(".vite/manifest.json")?;
    let json: serde_json::Value = serde_json::from_slice(&manifest.data).ok()?;
    let file = json.get(entry)?.get("file")?.as_str()?;
    Some(format!("/{file}"))
}

// --- Pages --------------------------------------------------------------------

#[derive(Clone)]
struct Link {
    href: String,
    label: String,
    current: bool,
}

/// What every page's frame needs (`templates/base.html`).
struct Layout {
    lang: String,
    locale: &'static str,
    site_name: &'static str,
    title: String,
    description: String,
    canonical: String,
    markdown: Option<String>,
    stylesheet: Option<String>,
    menu: Vec<Link>,
    footer: Vec<Link>,
    /// The way into the app, in the site's language (`?lang=`), so the app
    /// speaks it too. `/app` sends a stranger through the login.
    enter_url: String,
    json_ld: String,
}

impl SiteState {
    fn layout(
        &self,
        path: &str,
        title: &str,
        description: &str,
        markdown: Option<String>,
    ) -> Layout {
        let links = |place: Place| {
            self.pages
                .iter()
                .filter(|p| p.place == place)
                .map(|p| Link {
                    href: p.path(),
                    label: p.title.clone(),
                    current: p.path() == path,
                })
                .collect::<Vec<_>>()
        };
        let mut menu = links(Place::Menu);
        menu.push(Link {
            href: CONTACT_PATH.into(),
            label: "Contacto".into(),
            current: path == CONTACT_PATH,
        });
        let site = self.hosts.site_url();
        let full_title = if path == "/" {
            content::SITE_NAME.to_owned()
        } else {
            format!("{title} · {}", content::SITE_NAME)
        };
        let lang = content::SITE_LOCALE
            .split('_')
            .next()
            .unwrap_or("es")
            .to_owned();
        Layout {
            enter_url: format!("{}/app?lang={lang}", self.hosts.app_url()),
            lang,
            locale: content::SITE_LOCALE,
            site_name: content::SITE_NAME,
            title: full_title,
            description: description.to_owned(),
            canonical: format!("{site}{path}"),
            markdown,
            stylesheet: self.stylesheet.clone(),
            menu,
            footer: links(Place::Footer),
            json_ld: organization_json_ld(site),
        }
    }
}

/// schema.org data search engines read: who publishes the site.
fn organization_json_ld(site_url: &str) -> String {
    let json = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "Organization",
        "name": content::SITE_NAME,
        "description": content::SITE_DESCRIPTION,
        "url": site_url,
    })
    .to_string();
    // Inside <script>, "</" could close the element: escape it.
    json.replace("</", "<\\/")
}

#[derive(Template)]
#[template(path = "home.html")]
struct HomeTemplate {
    layout: Layout,
    body: String,
}

#[derive(Template)]
#[template(path = "page.html")]
struct PageTemplate {
    layout: Layout,
    /// The page's title, its one `<h1>`: the Markdown starts below it.
    heading: String,
    body: String,
}

#[derive(Template)]
#[template(path = "not_found.html")]
struct NotFoundTemplate {
    layout: Layout,
}

async fn home(State(site): State<Shared>) -> Response {
    let Some(page) = site.pages.iter().find(|p| p.place == Place::Home) else {
        return not_found(State(site)).await;
    };
    let layout = site.layout(
        "/",
        &page.title,
        &page.description,
        Some(page.markdown_path()),
    );
    render(
        StatusCode::OK,
        PAGE_CACHE,
        &HomeTemplate {
            layout,
            body: page.html.clone(),
        },
    )
}

/// `/<slug>` is the page; `/<slug>.md` (and `/index.md`) its Markdown copy.
async fn page(State(site): State<Shared>, Path(slug): Path<String>) -> Response {
    if let Some(stem) = slug.strip_suffix(".md") {
        let wanted = if stem == "index" { "" } else { stem };
        return match site.pages.iter().find(|p| p.slug == wanted) {
            Some(page) => markdown_copy(page),
            None => not_found(State(site)).await,
        };
    }
    match site
        .pages
        .iter()
        .find(|p| p.slug == slug && p.place != Place::Home)
    {
        Some(page) => {
            let layout = site.layout(
                &page.path(),
                &page.title,
                &page.description,
                Some(page.markdown_path()),
            );
            render(
                StatusCode::OK,
                PAGE_CACHE,
                &PageTemplate {
                    layout,
                    heading: page.title.clone(),
                    body: page.html.clone(),
                },
            )
        }
        None => not_found(State(site)).await,
    }
}

fn markdown_copy(page: &Page) -> Response {
    let body = format!(
        "# {}\n\n> {}\n\n{}\n",
        page.title, page.description, page.markdown
    );
    let mut response = text("text/markdown; charset=utf-8", body);
    // The HTML page is the one to index; this copy is for agents.
    response.headers_mut().insert(
        HeaderName::from_static("x-robots-tag"),
        HeaderValue::from_static("noindex"),
    );
    response
}

async fn not_found(State(site): State<Shared>) -> Response {
    let layout = site.layout(
        "/404",
        "No encuentro esta página",
        "La dirección no existe o ha cambiado.",
        None,
    );
    render(
        StatusCode::NOT_FOUND,
        "no-store",
        &NotFoundTemplate { layout },
    )
}

fn render(status: StatusCode, cache: &'static str, template: &impl Template) -> Response {
    match template.render() {
        Ok(html) => (
            status,
            [(header::CACHE_CONTROL, HeaderValue::from_static(cache))],
            Html(html),
        )
            .into_response(),
        Err(error) => {
            tracing::error!(%error, "template failed to render");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn text(content_type: &'static str, body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static(PAGE_CACHE)),
        ],
        body,
    )
        .into_response()
}

// --- Files for search engines and agents ----------------------------------------

async fn robots(State(site): State<Shared>) -> Response {
    // Search engines and AI agents are welcome: reaching people is the point.
    let body = format!(
        "User-agent: *\nAllow: /\n\nSitemap: {}/sitemap.xml\n",
        site.hosts.site_url()
    );
    text("text/plain; charset=utf-8", body)
}

async fn sitemap(State(site): State<Shared>) -> Response {
    let base = site.hosts.site_url();
    let mut paths: Vec<String> = site.pages.iter().map(Page::path).collect();
    paths.push(CONTACT_PATH.into());
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for path in paths {
        let _ = writeln!(xml, "  <url><loc>{base}{path}</loc></url>");
    }
    xml.push_str("</urlset>\n");
    text("application/xml; charset=utf-8", xml)
}

/// <https://llmstxt.org>: a map of the site in Markdown for AI agents.
async fn llms(State(site): State<Shared>) -> Response {
    let base = site.hosts.site_url();
    let mut body = format!(
        "# {}\n\n> {}\n\n## Páginas\n\n",
        content::SITE_NAME,
        content::SITE_DESCRIPTION
    );
    for page in &site.pages {
        let _ = writeln!(
            body,
            "- [{}]({base}{}): {}",
            page.title,
            page.markdown_path(),
            page.description
        );
    }
    let _ = writeln!(
        body,
        "\n## Contacto\n\n- [Formulario de contacto]({base}{CONTACT_PATH})"
    );
    text("text/markdown; charset=utf-8", body)
}

// --- Static files (built by Vite into web/dist) -----------------------------

async fn favicon(State(site): State<Shared>) -> Response {
    embedded(&site, "favicon.svg", "public, max-age=86400")
}

async fn asset(State(site): State<Shared>, Path(file): Path<String>) -> Response {
    // Vite puts a content hash in every name under assets/.
    embedded(
        &site,
        &format!("assets/{file}"),
        "public, max-age=31536000, immutable",
    )
}

fn embedded(site: &SiteState, path: &str, cache: &'static str) -> Response {
    match (site.assets)(path) {
        Some(file) => {
            let mime = file.metadata.mimetype().to_owned();
            Response::builder()
                .header(header::CONTENT_TYPE, mime)
                .header(header::CACHE_CONTROL, cache)
                .body(Body::from(file.data.into_owned()))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        // Never a page for a missing file: it would be cached as the file.
        None => (StatusCode::NOT_FOUND, "not found\n").into_response(),
    }
}

// --- Security headers -------------------------------------------------------

fn content_security_policy(allow: &[(String, String)]) -> String {
    let mut directives: Vec<(&str, Vec<String>)> = [
        ("default-src", "'self'"),
        ("script-src", "'self'"),
        ("style-src", "'self'"),
        ("img-src", "'self' data:"),
        ("font-src", "'self'"),
        ("connect-src", "'self'"),
        ("object-src", "'none'"),
        ("base-uri", "'self'"),
        ("form-action", "'self'"),
        ("frame-ancestors", "'none'"),
    ]
    .into_iter()
    .map(|(name, sources)| (name, sources.split(' ').map(str::to_owned).collect()))
    .collect();
    for (directive, source) in allow {
        match directives.iter_mut().find(|(name, _)| name == directive) {
            Some((_, sources)) => sources.push(source.clone()),
            None => directives.push((directive.as_str(), vec![source.clone()])),
        }
    }
    directives
        .iter()
        .map(|(name, sources)| format!("{name} {}", sources.join(" ")))
        .collect::<Vec<_>>()
        .join("; ")
}

async fn security_headers(
    State(csp): State<HeaderValue>,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let headers: &mut HeaderMap = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, csp);
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    response
}

// --- Contact form -----------------------------------------------------------------

/// The form's fields. `website` is the honeypot: hidden from people (CSS
/// class `hp`, `aria-hidden`, out of the tab order), filled in by bots.
#[derive(Debug, Default, Deserialize)]
struct ContactFields {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    website: String,
    #[serde(default)]
    token: String,
}

/// What the form says above its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Notice {
    None,
    /// Sent faster than a person types.
    TooFast,
    /// Left open for hours, or rendered before the server restarted.
    Expired,
    /// Delivery failed; what they wrote is still in the form.
    SendFailed,
}

#[derive(Template)]
#[template(path = "contact.html")]
struct ContactTemplate {
    layout: Layout,
    action: &'static str,
    token: String,
    name: String,
    email: String,
    message: String,
    notice: Notice,
    errors: Vec<ContactError>,
}

impl ContactTemplate {
    /// The sentence for a field's error, if it has one.
    fn error(&self, field: &str) -> Option<&'static str> {
        self.errors
            .iter()
            .find(|e| e.field() == field)
            .map(|e| contact_copy(*e))
    }
    fn invalid(&self, field: &str) -> bool {
        self.error(field).is_some()
    }
}

/// The form's error sentences, in the project's voice (hub-brand rules).
fn contact_copy(error: ContactError) -> &'static str {
    match error {
        ContactError::NameRequired => "Dime cómo te llamas.",
        ContactError::NameTooLong => "El nombre es demasiado largo.",
        ContactError::EmailInvalid => "Revisa el correo: lo necesito para responderte.",
        ContactError::MessageRequired => "Escribe tu mensaje.",
        ContactError::MessageTooLong => "El mensaje es demasiado largo; resúmelo un poco.",
    }
}

#[derive(Template)]
#[template(path = "contact_sent.html")]
struct ContactSentTemplate {
    layout: Layout,
}

impl SiteState {
    fn contact_page(
        &self,
        status: StatusCode,
        fields: &ContactFields,
        notice: Notice,
        errors: Vec<ContactError>,
    ) -> Response {
        let layout = self.layout(
            CONTACT_PATH,
            "Contacto",
            "Escríbeme y te respondo por correo.",
            None,
        );
        render(
            status,
            "no-store",
            &ContactTemplate {
                layout,
                action: CONTACT_PATH,
                token: self.guard.issue(now()),
                name: fields.name.clone(),
                email: fields.email.clone(),
                message: fields.message.clone(),
                notice,
                errors,
            },
        )
    }

    fn contact_sent(&self) -> Response {
        let layout = self.layout(
            CONTACT_PATH,
            "Mensaje enviado",
            "He recibido tu mensaje.",
            None,
        );
        render(StatusCode::OK, "no-store", &ContactSentTemplate { layout })
    }
}

async fn contact_form(State(site): State<Shared>) -> Response {
    site.contact_page(
        StatusCode::OK,
        &ContactFields::default(),
        Notice::None,
        Vec::new(),
    )
}

async fn contact_send(State(site): State<Shared>, Form(fields): Form<ContactFields>) -> Response {
    // A bot filled in the field people cannot see: pretend it worked, so it
    // learns nothing.
    if !fields.website.is_empty() {
        tracing::info!("contact form: honeypot filled, message dropped");
        return site.contact_sent();
    }
    match site.guard.check(&fields.token, now(), site.contact_min_age) {
        Ok(()) => {}
        Err(TokenProblem::TooFast) => {
            return site.contact_page(
                StatusCode::UNPROCESSABLE_ENTITY,
                &fields,
                Notice::TooFast,
                Vec::new(),
            );
        }
        Err(TokenProblem::Invalid) => {
            return site.contact_page(
                StatusCode::UNPROCESSABLE_ENTITY,
                &fields,
                Notice::Expired,
                Vec::new(),
            );
        }
    }
    let message = match ContactMessage::new(&fields.name, &fields.email, &fields.message) {
        Ok(message) => message,
        Err(errors) => {
            return site.contact_page(
                StatusCode::UNPROCESSABLE_ENTITY,
                &fields,
                Notice::None,
                errors,
            );
        }
    };
    match site.send_contact.handle(&message).await {
        Ok(()) => site.contact_sent(),
        Err(error) => {
            tracing::error!(error = %error, cause = ?std::error::Error::source(&error), "contact message not delivered");
            site.contact_page(
                StatusCode::SERVICE_UNAVAILABLE,
                &fields,
                Notice::SendFailed,
                Vec::new(),
            )
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// --- Form token: when the form was rendered, signed ---------------------------------

/// Signs the moment a form was rendered, so the server can tell how long
/// the person took, without storing anything. The key is new at every
/// start: a form rendered before a restart is shown again with a fresh
/// token and everything the person wrote (no secret to configure).
struct FormGuard {
    key: [u8; 32],
}

#[derive(Debug, PartialEq, Eq)]
enum TokenProblem {
    TooFast,
    Invalid,
}

impl FormGuard {
    fn random() -> Self {
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).expect("the OS random source works");
        Self { key }
    }

    fn mac(&self) -> Hmac<Sha256> {
        <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key).expect("HMAC takes any key length")
    }

    fn issue(&self, at: u64) -> String {
        let mut mac = self.mac();
        mac.update(&at.to_be_bytes());
        let signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        format!("{at}.{signature}")
    }

    fn check(&self, token: &str, now: u64, min_age: Duration) -> Result<(), TokenProblem> {
        let (at, signature) = token.split_once('.').ok_or(TokenProblem::Invalid)?;
        let at: u64 = at.parse().map_err(|_| TokenProblem::Invalid)?;
        let signature = URL_SAFE_NO_PAD
            .decode(signature)
            .map_err(|_| TokenProblem::Invalid)?;
        let mut mac = self.mac();
        mac.update(&at.to_be_bytes());
        mac.verify_slice(&signature)
            .map_err(|_| TokenProblem::Invalid)?;
        let age = now.checked_sub(at).ok_or(TokenProblem::Invalid)?;
        if age > CONTACT_MAX_AGE.as_secs() {
            return Err(TokenProblem::Invalid);
        }
        if age < min_age.as_secs() {
            return Err(TokenProblem::TooFast);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_valid_between_min_and_max_age() {
        let guard = FormGuard::random();
        let token = guard.issue(1_000);
        let min = Duration::from_secs(3);
        assert_eq!(guard.check(&token, 1_001, min), Err(TokenProblem::TooFast));
        assert_eq!(guard.check(&token, 1_003, min), Ok(()));
        let max = CONTACT_MAX_AGE.as_secs();
        assert_eq!(guard.check(&token, 1_000 + max, min), Ok(()));
        assert_eq!(
            guard.check(&token, 1_001 + max, min),
            Err(TokenProblem::Invalid)
        );
        // From the future (clock skew, tampering).
        assert_eq!(guard.check(&token, 999, min), Err(TokenProblem::Invalid));
    }

    #[test]
    fn a_token_signed_by_another_start_or_edited_is_refused() {
        let guard = FormGuard::random();
        let other = FormGuard::random();
        let min = Duration::ZERO;
        assert_eq!(
            guard.check(&other.issue(1_000), 1_010, min),
            Err(TokenProblem::Invalid)
        );
        // Moving the time back to look older keeps the old signature.
        let token = guard.issue(1_000);
        let forged = token.replacen("1000", "900", 1);
        assert_eq!(guard.check(&forged, 1_010, min), Err(TokenProblem::Invalid));
        for junk in ["", "abc", "1000", "1000.", "x.y"] {
            assert_eq!(guard.check(junk, 1_010, min), Err(TokenProblem::Invalid));
        }
    }

    #[test]
    fn csp_allows_only_this_origin_plus_what_is_added() {
        let csp = content_security_policy(&[("script-src".into(), "https://js.stripe.com".into())]);
        assert!(csp.contains("script-src 'self' https://js.stripe.com"));
        assert!(csp.contains("frame-ancestors 'none'"));
        assert!(!csp.contains("unsafe-inline"));
    }
}
