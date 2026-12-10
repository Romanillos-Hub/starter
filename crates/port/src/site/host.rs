//! One server, two hosts: the public site on `SITE_URL` (`example.org`) and
//! the app on `APP_URL` (`app.example.org`), chosen by the request's host.
//!
//! - The site's `www.` twin answers `301` to the same path on the site, so
//!   search engines see one address per page. (If `SITE_URL` itself starts
//!   with `www.`, the bare domain is the twin.)
//! - A host that is neither (the platform's own hostname, an IP) reaches
//!   only the `any_host` router, meant for `/health`, `/healthz` and
//!   `/metrics`; everything else answers `421 Misdirected Request`. Health
//!   checks keep working whatever name they use, and the app is never
//!   served under an address its tokens and links do not expect.
//!
//! Why two hosts and not two paths: the browser keeps `localStorage` per
//! origin. The app keeps its tokens there; the site loads third-party
//! scripts (payments, captcha). On separate origins those scripts cannot
//! read the tokens.
use axum::{
    Router,
    body::Body,
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use tower::ServiceExt as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosts {
    site: Origin,
    app: Origin,
    site_twin: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Origin {
    /// `https://example.org`, no trailing slash.
    url: String,
    /// `example.org`, lowercase, without the scheme's default port.
    authority: String,
}

impl Origin {
    fn parse(name: &str, raw: &str) -> Result<Self, String> {
        let raw = raw.trim().trim_end_matches('/');
        let (scheme, authority) = raw
            .split_once("://")
            .ok_or_else(|| format!("{name} must be a URL like https://example.org, not '{raw}'"))?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return Err(format!("{name} must start with http:// or https://"));
        }
        if authority.is_empty() || authority.contains(['/', '?', '#', '@', ' ']) {
            return Err(format!(
                "{name} must be only scheme and host (and port), no path: '{raw}'"
            ));
        }
        let authority = normalize(authority, &scheme);
        Ok(Self {
            url: format!("{scheme}://{authority}"),
            authority,
        })
    }
}

/// Lowercase, and drop `:80` / `:443` when they are the scheme's default
/// (a `Host` header may carry them or not).
fn normalize(authority: &str, scheme: &str) -> String {
    let authority = authority.to_ascii_lowercase();
    let default = if scheme == "https" { ":443" } else { ":80" };
    authority
        .strip_suffix(default)
        .map(str::to_owned)
        .unwrap_or(authority)
}

impl Hosts {
    pub fn new(site_url: &str, app_url: &str) -> Result<Self, String> {
        let site = Origin::parse("SITE_URL", site_url)?;
        let app = Origin::parse("APP_URL", app_url)?;
        if site.authority == app.authority {
            return Err("SITE_URL and APP_URL must be different hosts".into());
        }
        let site_twin = match site.authority.strip_prefix("www.") {
            Some(bare) => bare.to_owned(),
            None => format!("www.{}", site.authority),
        };
        if site_twin == app.authority {
            return Err("APP_URL cannot be the www. twin of SITE_URL".into());
        }
        Ok(Self {
            site,
            app,
            site_twin,
        })
    }

    /// `https://example.org`: for canonical links, the sitemap, redirects.
    pub fn site_url(&self) -> &str {
        &self.site.url
    }
    /// `https://app.example.org`: for the site's links into the app.
    pub fn app_url(&self) -> &str {
        &self.app.url
    }
}

#[derive(Clone)]
struct Routers {
    hosts: Hosts,
    site: Router,
    app: Router,
    any_host: Router,
}

/// Put the three routers behind one, chosen by host. Every router must be
/// complete (state applied, layers on); wrap the result in the telemetry
/// layer as usual.
pub fn by_host(hosts: Hosts, site: Router, app: Router, any_host: Router) -> Router {
    let any_host = any_host.fallback(|| async {
        (
            StatusCode::MISDIRECTED_REQUEST,
            "This host is not served here.\n",
        )
    });
    Router::new().fallback(dispatch).with_state(Routers {
        hosts,
        site,
        app,
        any_host,
    })
}

async fn dispatch(State(routers): State<Routers>, request: Request) -> Response {
    let host = request_host(&request);
    let router = match host.as_deref() {
        Some(h) if h == routers.hosts.site.authority => routers.site,
        Some(h) if h == routers.hosts.app.authority => routers.app,
        Some(h) if h == routers.hosts.site_twin => {
            return to_site(&routers.hosts, &request);
        }
        _ => routers.any_host,
    };
    match router.oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

/// HTTP/2 carries the host in the URI (`:authority`), HTTP/1.1 in `Host`.
fn request_host(request: &Request) -> Option<String> {
    let raw = request
        .uri()
        .authority()
        .map(|a| a.as_str().to_owned())
        .or_else(|| {
            request
                .headers()
                .get(header::HOST)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        })?;
    let scheme = request.uri().scheme_str().unwrap_or("http");
    // Without the scheme (behind a proxy) both default ports are dropped.
    let host = normalize(&raw, scheme);
    Some(normalize(&host, "https"))
}

fn to_site(hosts: &Hosts, request: &Request) -> Response {
    let path = request.uri().path_and_query().map_or("/", |p| p.as_str());
    let location = format!("{}{path}", hosts.site.url);
    match HeaderValue::from_str(&location) {
        Ok(value) => Response::builder()
            .status(StatusCode::MOVED_PERMANENTLY)
            .header(header::LOCATION, value)
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(_) => StatusCode::BAD_REQUEST.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_checked_and_normalized() {
        let hosts = Hosts::new("https://Example.org/", "https://app.example.org:443").unwrap();
        assert_eq!(hosts.site_url(), "https://example.org");
        assert_eq!(hosts.app_url(), "https://app.example.org");
        assert_eq!(hosts.site_twin, "www.example.org");

        let www = Hosts::new("https://www.example.org", "https://app.example.org").unwrap();
        assert_eq!(www.site_twin, "example.org");

        for (site, app) in [
            ("example.org", "https://app.example.org"),
            ("ftp://example.org", "https://app.example.org"),
            ("https://example.org/web", "https://app.example.org"),
            ("https://example.org", "https://example.org"),
            ("https://example.org", "https://www.example.org"),
        ] {
            assert!(Hosts::new(site, app).is_err(), "{site} {app}");
        }
    }

    #[test]
    fn dev_hosts_keep_their_port() {
        let hosts = Hosts::new(
            "http://starter.localhost:8000",
            "http://app.starter.localhost:8000",
        )
        .unwrap();
        assert_eq!(hosts.site.authority, "starter.localhost:8000");
    }
}
