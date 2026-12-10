//! Rate limiting for any axum router (hub common). On by default; configured
//! per router with a requests-per-minute number where zero or a negative
//! value turns it off.
//!
//! One token bucket per client, in memory: a client may burst up to the
//! limit and then proceeds at `limit / 60` requests per second. Being in
//! memory means the limit is per process; with several replicas each one
//! enforces it separately.
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderName, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};

/// Paths that are never limited: probes and scrapers must not be able to
/// fail because real traffic is heavy. (`/health` caches its result, so
/// leaving it unlimited cannot be used to load the database.)
const EXEMPT_PATHS: [&str; 3] = ["/healthz", "/health", "/metrics"];

/// Above this many tracked clients, idle ones are dropped.
const SWEEP_THRESHOLD: usize = 10_000;

#[derive(Clone)]
pub struct RateLimit {
    /// `None` = disabled.
    inner: Option<Arc<Inner>>,
}

struct Inner {
    per_minute: f64,
    client_ip_header: Option<HeaderName>,
    buckets: Mutex<HashMap<IpAddr, Bucket>>,
}

struct Bucket {
    tokens: f64,
    updated: Instant,
}

impl RateLimit {
    /// `per_minute <= 0` disables limiting.
    ///
    /// `client_ip_header`: leave `None` when clients connect directly. Behind
    /// a reverse proxy every request comes from the proxy's address, so name
    /// the header the proxy sets (`x-forwarded-for`, `x-real-ip`). Only do
    /// that when a proxy you control really is in front: otherwise the
    /// header is client-supplied and the limit can be dodged by changing it.
    pub fn new(per_minute: i64, client_ip_header: Option<&str>) -> Result<Self, String> {
        if per_minute <= 0 {
            return Ok(Self { inner: None });
        }
        let client_ip_header = client_ip_header
            .filter(|h| !h.trim().is_empty())
            .map(|h| HeaderName::try_from(h.trim().to_ascii_lowercase()))
            .transpose()
            .map_err(|e| format!("invalid client IP header name: {e}"))?;
        #[allow(clippy::cast_precision_loss)] // limits are small numbers
        let per_minute = per_minute as f64;
        Ok(Self {
            inner: Some(Arc::new(Inner {
                per_minute,
                client_ip_header,
                buckets: Mutex::default(),
            })),
        })
    }

    /// Build from an environment variable's raw value: unset uses `default`,
    /// anything that is not an integer is a startup error (a typo must not
    /// silently mean "unlimited").
    pub fn from_env_value(
        var: &str,
        raw: Option<&str>,
        default: i64,
        client_ip_header: Option<&str>,
    ) -> Result<Self, String> {
        let per_minute = match raw.map(str::trim).filter(|v| !v.is_empty()) {
            None => default,
            Some(v) => v
                .parse::<i64>()
                .map_err(|_| format!("{var} must be an integer, got {v:?}"))?,
        };
        Self::new(per_minute, client_ip_header)
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.is_some()
    }

    /// Apply to every route of `router` (except health probes).
    pub fn layer<S: Clone + Send + Sync + 'static>(&self, router: Router<S>) -> Router<S> {
        match &self.inner {
            None => router,
            Some(_) => router.layer(middleware::from_fn_with_state(self.clone(), enforce)),
        }
    }

    /// Take one token for `client`. `Err` carries how long until the next
    /// request would be allowed.
    pub fn check(&self, client: IpAddr, now: Instant) -> Result<(), Duration> {
        let Some(inner) = &self.inner else {
            return Ok(());
        };
        let capacity = inner.per_minute;
        let per_second = capacity / 60.0;
        let mut buckets = inner.buckets.lock().unwrap();

        if buckets.len() >= SWEEP_THRESHOLD {
            // A bucket that has refilled completely is indistinguishable
            // from a client we have never seen, so it can be forgotten.
            buckets.retain(|_, b| refilled(b, now, per_second, capacity) < capacity);
        }

        let bucket = buckets.entry(client_key(client)).or_insert(Bucket {
            tokens: capacity,
            updated: now,
        });
        bucket.tokens = refilled(bucket, now, per_second, capacity);
        bucket.updated = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            Ok(())
        } else {
            Err(Duration::from_secs_f64((1.0 - bucket.tokens) / per_second))
        }
    }
}

fn refilled(bucket: &Bucket, now: Instant, per_second: f64, capacity: f64) -> f64 {
    let elapsed = now.saturating_duration_since(bucket.updated).as_secs_f64();
    (bucket.tokens + elapsed * per_second).min(capacity)
}

/// One IPv6 customer usually owns a whole /64 and can use any address in it,
/// so limit the network, not the single address.
fn client_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                IpAddr::V4(v4)
            } else {
                let s = v6.segments();
                IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        }
    }
}

async fn enforce(State(limit): State<RateLimit>, request: Request, next: Next) -> Response {
    if EXEMPT_PATHS.contains(&request.uri().path()) {
        return next.run(request).await;
    }
    let client = limit
        .inner
        .as_deref()
        .and_then(|inner| client_ip(inner, &request));
    // If the client cannot be identified (misconfigured header, no peer
    // address), everyone unidentified shares one bucket: failing closed-ish
    // is better than silently not limiting.
    let client = client.unwrap_or(IpAddr::V6(Ipv6Addr::UNSPECIFIED));

    match limit.check(client, Instant::now()) {
        Ok(()) => next.run(request).await,
        Err(wait) => {
            let seconds = wait.as_secs_f64().ceil().max(1.0);
            let body = serde_json::json!({
                "slug": "rate-limited",
                "message": "too many requests; retry later",
            });
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let retry_after = (seconds as u64).to_string();
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, retry_after)],
                Json(body),
            )
                .into_response()
        }
    }
}

fn client_ip(inner: &Inner, request: &Request) -> Option<IpAddr> {
    if let Some(name) = &inner.client_ip_header {
        // Proxies APPEND to x-forwarded-for, so the last entry is the one
        // our own proxy wrote; earlier entries are whatever the client sent.
        return request
            .headers()
            .get(name)?
            .to_str()
            .ok()?
            .rsplit(',')
            .next()?
            .trim()
            .parse()
            .ok();
    }
    // Present when the server is started with
    // `into_make_service_with_connect_info::<SocketAddr>()`.
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn allows_a_burst_then_refuses_then_refills() {
        let limit = RateLimit::new(60, None).unwrap(); // 1 per second
        let (t0, client) = (Instant::now(), ip("203.0.113.7"));
        for _ in 0..60 {
            assert!(limit.check(client, t0).is_ok());
        }
        let wait = limit.check(client, t0).unwrap_err();
        assert!((wait.as_secs_f64() - 1.0).abs() < 0.01, "{wait:?}");

        assert!(
            limit
                .check(client, t0 + Duration::from_millis(500))
                .is_err()
        );
        assert!(
            limit
                .check(client, t0 + Duration::from_millis(1600))
                .is_ok()
        );
        assert!(
            limit
                .check(client, t0 + Duration::from_millis(1700))
                .is_err()
        );
    }

    #[test]
    fn clients_are_limited_independently() {
        let limit = RateLimit::new(1, None).unwrap();
        let t0 = Instant::now();
        assert!(limit.check(ip("203.0.113.1"), t0).is_ok());
        assert!(limit.check(ip("203.0.113.1"), t0).is_err());
        assert!(limit.check(ip("203.0.113.2"), t0).is_ok());
    }

    #[test]
    fn ipv6_is_limited_per_slash_64() {
        let limit = RateLimit::new(1, None).unwrap();
        let t0 = Instant::now();
        assert!(limit.check(ip("2001:db8:1:2::1"), t0).is_ok());
        assert!(
            limit.check(ip("2001:db8:1:2:ffff::9"), t0).is_err(),
            "same /64"
        );
        assert!(
            limit.check(ip("2001:db8:1:3::1"), t0).is_ok(),
            "different /64"
        );
    }

    #[test]
    fn zero_or_negative_disables() {
        for off in [0, -1] {
            let limit = RateLimit::new(off, None).unwrap();
            assert!(!limit.is_enabled());
            let t0 = Instant::now();
            assert!((0..10_000).all(|_| limit.check(ip("203.0.113.1"), t0).is_ok()));
        }
    }

    #[test]
    fn env_value_parsing() {
        let parse = |raw| RateLimit::from_env_value("RATE_LIMIT_PER_MINUTE", raw, 300, None);
        assert!(parse(None).unwrap().is_enabled(), "unset uses the default");
        assert!(
            parse(Some("")).unwrap().is_enabled(),
            "empty uses the default"
        );
        assert!(!parse(Some("0")).unwrap().is_enabled());
        assert!(!parse(Some(" -5 ")).unwrap().is_enabled());
        assert!(
            parse(Some("lots")).is_err(),
            "a typo must not mean unlimited"
        );
        assert!(RateLimit::new(10, Some("not a header")).is_err());
    }

    #[test]
    fn idle_clients_are_forgotten() {
        let limit = RateLimit::new(60, None).unwrap();
        let t0 = Instant::now();
        for i in 0..SWEEP_THRESHOLD {
            let n = u32::try_from(i).unwrap();
            limit.check(IpAddr::V4(n.into()), t0).unwrap();
        }
        // Two seconds later every bucket has refilled; the next call sweeps.
        limit
            .check(ip("203.0.113.1"), t0 + Duration::from_secs(2))
            .unwrap();
        assert_eq!(
            limit.inner.as_ref().unwrap().buckets.lock().unwrap().len(),
            1
        );
    }
}
