//! Rate limiting for any axum router (hub common). On by default; configured
//! per router with a requests-per-minute number where zero or a negative
//! value turns it off.
//!
//! One token bucket per client, in memory: a client may burst up to the
//! limit and then proceeds at `limit / 60` requests per second
//! (`RateLimit::bucket` sets the two apart: a few at once, then one every so
//! often). Being in memory means the limit is per process; with several
//! replicas each one enforces it separately.
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderName, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};

use crate::error::ApiError;

/// Paths that are never limited: probes and scrapers must not be able to
/// fail because real traffic is heavy. (`/health` caches its result, so
/// leaving it unlimited cannot be used to load the database.)
const EXEMPT_PATHS: [&str; 3] = ["/healthz", "/health", "/metrics"];

/// Above this many tracked clients, idle ones are dropped.
const SWEEP_THRESHOLD: usize = 10_000;

/// At most one line in the log this often about requests whose address could
/// not be read: whoever sends them must not be able to fill it.
const WARN_EVERY: Duration = Duration::from_mins(1);

#[derive(Clone)]
pub struct RateLimit {
    /// `None` = disabled.
    inner: Option<Arc<Inner>>,
}

struct Inner {
    /// How many at once, from a client that has been quiet.
    capacity: f64,
    per_second: f64,
    client_ip_header: Option<HeaderName>,
    buckets: Mutex<HashMap<IpAddr, Bucket>>,
    /// When `WARN_EVERY` last let a line through.
    warned: Mutex<Option<Instant>>,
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
        #[allow(clippy::cast_precision_loss)] // limits are small numbers
        let per_second = per_minute as f64 / 60.0;
        Self::with_rate(per_minute, per_second, client_ip_header)
    }

    /// `burst` at once, then one more every `refill`; for what is done now
    /// and then, where a number per minute is too coarse. `burst <= 0`
    /// disables limiting. `client_ip_header` as in `new`.
    pub fn bucket(
        burst: i64,
        refill: Duration,
        client_ip_header: Option<&str>,
    ) -> Result<Self, String> {
        if refill.is_zero() {
            return Err("the time between requests must be longer than zero".into());
        }
        Self::with_rate(burst, 1.0 / refill.as_secs_f64(), client_ip_header)
    }

    fn with_rate(
        burst: i64,
        per_second: f64,
        client_ip_header: Option<&str>,
    ) -> Result<Self, String> {
        if burst <= 0 {
            return Ok(Self { inner: None });
        }
        let client_ip_header = client_ip_header
            .filter(|h| !h.trim().is_empty())
            .map(|h| HeaderName::try_from(h.trim().to_ascii_lowercase()))
            .transpose()
            .map_err(|e| format!("invalid client IP header name: {e}"))?;
        #[allow(clippy::cast_precision_loss)] // limits are small numbers
        let capacity = burst as f64;
        Ok(Self {
            inner: Some(Arc::new(Inner {
                capacity,
                per_second,
                client_ip_header,
                buckets: Mutex::default(),
                warned: Mutex::default(),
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
        Self::new(integer(var, raw, default)?, client_ip_header)
    }

    /// `bucket` from two environment variables, `<var>_BURST` and
    /// `<var>_REFILL_SECONDS`, read as `from_env_value` reads its one.
    pub fn bucket_from_env(
        var: &str,
        get: impl Fn(&str) -> Option<String>,
        default: (i64, i64),
        client_ip_header: Option<&str>,
    ) -> Result<Self, String> {
        let read = |name: &str, default| integer(name, get(name).as_deref(), default);
        let burst = read(&format!("{var}_BURST"), default.0)?;
        let name = format!("{var}_REFILL_SECONDS");
        let seconds = u64::try_from(read(&name, default.1)?)
            .ok()
            .filter(|seconds| *seconds > 0)
            .ok_or_else(|| {
                format!("{name} must be 1 or more ({var}_BURST=0 turns the limit off)")
            })?;
        Self::bucket(burst, Duration::from_secs(seconds), client_ip_header)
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
        let (capacity, per_second) = (inner.capacity, inner.per_second);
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

fn integer(var: &str, raw: Option<&str>, default: i64) -> Result<i64, String> {
    match raw.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(default),
        Some(v) => v
            .parse()
            .map_err(|_| format!("{var} must be an integer, got {v:?}")),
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
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let retry_after = (seconds as u64).to_string();
            let error = ApiError::plain(
                StatusCode::TOO_MANY_REQUESTS,
                "rate-limited",
                "too many requests; retry later",
            );
            ([(header::RETRY_AFTER, retry_after)], error).into_response()
        }
    }
}

fn client_ip(inner: &Inner, request: &Request) -> Option<IpAddr> {
    if let Some(name) = &inner.client_ip_header {
        let client = forwarded_ip(request.headers(), name);
        if client.is_none() {
            inner.warn_unidentified(name, Instant::now());
        }
        return client;
    }
    // Present when the server is started with
    // `into_make_service_with_connect_info::<SocketAddr>()`.
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip())
}

/// Proxies APPEND to x-forwarded-for, to the line that came or as a line of
/// their own, so the last entry of the last line is the one our own proxy
/// wrote; every other one is whatever the client sent. One that cannot be read
/// is therefore no address: never the one before it.
fn forwarded_ip(headers: &HeaderMap, name: &HeaderName) -> Option<IpAddr> {
    let line = headers.get_all(name).iter().next_back()?;
    let entry = line.to_str().ok()?.rsplit(',').next()?.trim();
    // `203.0.113.7` and `2001:db8::1`, or with a port: `203.0.113.7:4711`
    // and `[2001:db8::1]:4711`.
    entry
        .parse()
        .or_else(|_| entry.parse::<SocketAddr>().map(|address| address.ip()))
        .ok()
}

impl Inner {
    /// Without the header's value, which is somebody's address.
    fn warn_unidentified(&self, header: &HeaderName, now: Instant) {
        let mut warned = self.warned.lock().unwrap();
        if warned.is_none_or(|last| now.saturating_duration_since(last) >= WARN_EVERY) {
            *warned = Some(now);
            tracing::warn!(
                %header,
                "no client address in the header CLIENT_IP_HEADER names: \
                 those requests share one rate limit"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use axum::http::HeaderValue;
    use tracing::{
        Event, Level, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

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
    fn a_bucket_allows_a_few_at_once_then_one_every_so_often() {
        let limit = RateLimit::bucket(3, Duration::from_mins(3), None).unwrap();
        let (t0, client) = (Instant::now(), ip("203.0.113.7"));
        let after = |seconds| limit.check(client, t0 + Duration::from_secs(seconds));
        for _ in 0..3 {
            assert!(after(0).is_ok());
        }
        assert_eq!(after(0).unwrap_err().as_secs_f64().round(), 180.0);
        assert!(after(179).is_err());
        assert!(after(181).is_ok(), "one more after three minutes");
        assert!(after(182).is_err(), "and only one");
        // Quiet for long: three again, never more.
        for _ in 0..3 {
            assert!(after(3600).is_ok());
        }
        assert!(after(3600).is_err());
        assert!(RateLimit::bucket(3, Duration::ZERO, None).is_err());
    }

    #[test]
    fn bucket_env_values() {
        let read = |burst: &'static str, seconds: &'static str| {
            let get = move |name: &str| match name {
                "X_BURST" => Some(burst.to_owned()),
                "X_REFILL_SECONDS" => Some(seconds.to_owned()),
                other => panic!("asked for {other}"),
            };
            RateLimit::bucket_from_env("X", get, (3, 180), None)
        };
        let limit = read("", "").unwrap();
        let inner = limit.inner.as_ref().unwrap();
        assert!((inner.capacity - 3.0).abs() < f64::EPSILON);
        assert!((inner.per_second * 180.0 - 1.0).abs() < 1e-9);
        assert!(!read("0", "").unwrap().is_enabled());
        for (burst, seconds, named) in [
            ("few", "", "X_BURST"),
            ("", "soon", "X_REFILL_SECONDS"),
            ("", "0", "X_REFILL_SECONDS"),
            ("", "-5", "X_REFILL_SECONDS"),
        ] {
            let error = read(burst, seconds).err().unwrap();
            assert!(error.contains(named), "{error}");
        }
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

    fn forwarded(lines: &[&'static str]) -> Request {
        let mut request = Request::default();
        for line in lines {
            let line = HeaderValue::from_static(line);
            request.headers_mut().append("x-forwarded-for", line);
        }
        request
    }

    #[test]
    fn the_client_is_the_last_entry_of_the_last_line() {
        let limit = RateLimit::new(60, Some("X-Forwarded-For")).unwrap();
        let inner = limit.inner.as_ref().unwrap();
        for (lines, client) in [
            (&["203.0.113.7"][..], Some("203.0.113.7")),
            (&["198.51.100.1, 203.0.113.7"], Some("203.0.113.7")),
            // The client's own line, and then the proxy's.
            (&["198.51.100.1", "203.0.113.7"], Some("203.0.113.7")),
            (
                &["198.51.100.1, 8.8.8.8", "203.0.113.7:4711"],
                Some("203.0.113.7"),
            ),
            (&["2001:db8::1"], Some("2001:db8::1")),
            (&["[2001:db8::1]:4711"], Some("2001:db8::1")),
            // What cannot be read is never replaced by what the client wrote.
            (&["198.51.100.1", "unknown"], None),
            (&["198.51.100.1,"], None),
            (&["198.51.100.1", ""], None),
            (&[], None),
        ] {
            let found = client_ip(inner, &forwarded(lines));
            assert_eq!(found, client.map(ip), "{lines:?}");
        }
    }

    /// Every message and field of the warnings logged while `run` runs.
    fn warnings(run: impl FnOnce()) -> Vec<String> {
        #[derive(Clone, Default)]
        struct Log(Arc<Mutex<Vec<String>>>);
        struct Line<'a>(&'a mut String);
        impl Visit for Line<'_> {
            fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
                let _ = write!(self.0, "{field}={value:?} ");
            }
        }
        impl Subscriber for Log {
            fn enabled(&self, metadata: &Metadata<'_>) -> bool {
                *metadata.level() == Level::WARN
            }
            fn new_span(&self, _: &Attributes<'_>) -> Id {
                Id::from_u64(1)
            }
            fn record(&self, _: &Id, _: &Record<'_>) {}
            fn record_follows_from(&self, _: &Id, _: &Id) {}
            fn event(&self, event: &Event<'_>) {
                let mut line = String::new();
                event.record(&mut Line(&mut line));
                self.0.lock().unwrap().push(line);
            }
            fn enter(&self, _: &Id) {}
            fn exit(&self, _: &Id) {}
        }
        let log = Log::default();
        tracing::subscriber::with_default(log.clone(), run);
        log.0.lock().unwrap().clone()
    }

    #[test]
    fn an_address_that_cannot_be_read_is_logged_now_and_then_and_never_shown() {
        let limit = RateLimit::new(60, Some("x-forwarded-for")).unwrap();
        let inner = limit.inner.as_ref().unwrap();
        let logged = warnings(|| {
            for _ in 0..1_000 {
                client_ip(inner, &forwarded(&["198.51.100.1, somebody"]));
                client_ip(inner, &forwarded(&[]));
            }
        });
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert!(logged[0].contains("x-forwarded-for"), "{logged:?}");
        for private in ["198.51", "somebody"] {
            assert!(!logged[0].contains(private), "{logged:?}");
        }
        let later = Instant::now() + WARN_EVERY;
        let name = HeaderName::from_static("x-forwarded-for");
        assert_eq!(warnings(|| inner.warn_unidentified(&name, later)).len(), 1);

        let fine = RateLimit::new(60, Some("x-forwarded-for")).unwrap();
        let inner = fine.inner.as_ref().unwrap();
        let logged = warnings(|| {
            client_ip(inner, &forwarded(&["203.0.113.7"]));
        });
        assert!(logged.is_empty(), "{logged:?}");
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
