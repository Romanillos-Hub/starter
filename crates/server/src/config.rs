//! Configuration: environment variables only, read once at startup into a
//! typed `Config`. Nothing else in the codebase reads the environment.
//!
//! Every variable is optional: with none set the service starts on SQLite at
//! `./data/starter.db` with a generated signing key, and says so at `warn`.
//! A value that is present but invalid is a startup error naming the
//! variable. Every variable is listed in `.env.example`.
use std::{net::SocketAddr, path::PathBuf};

use identity::domain::{Email, Locale, PlainPassword};
use kit::{rate_limit::RateLimit, storage::S3Config, telemetry::TelemetryConfig};

pub const SERVICE: &str = "starter";

/// `BOOTSTRAP_ADMIN_EMAIL` + `BOOTSTRAP_ADMIN_PASSWORD`, both or neither.
pub struct BootstrapAdminConfig {
    pub email: Email,
    pub password: PlainPassword,
}

pub struct Config {
    pub database_url: Option<String>,
    pub default_sqlite_file: PathBuf,
    pub http_addr: SocketAddr,
    pub telemetry: TelemetryConfig,
    pub metrics_enabled: bool,
    pub metrics_token: Option<String>,
    pub rate_limit: RateLimit,
    pub auth_rate_limit: RateLimit,
    /// `false`: `AUTH_ISSUER` is unset and `auth_issuer` is a localhost
    /// default (logged at `warn`; set it in every deployment).
    pub auth_issuer_set: bool,
    pub auth_issuer: String,
    pub auth_audience: String,
    pub auth_signing_key_pem: Option<String>,
    pub default_key_file: PathBuf,
    pub bootstrap_admin: Option<BootstrapAdminConfig>,
    pub default_locale: Locale,
    pub s3: Option<S3Config>,
    pub default_files_dir: PathBuf,
    pub smtp_url: Option<String>,
    pub mail_from: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// `lookup` is `std::env::var` in `main` and a map in tests.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        // Blank counts as unset, so `FOO=` in a .env file means "default".
        let get = |name: &str| {
            lookup(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };

        let http_addr: SocketAddr = get("HTTP_ADDR")
            .as_deref()
            .unwrap_or("0.0.0.0:8080")
            .parse()
            .map_err(|e| format!("HTTP_ADDR must be an address like 0.0.0.0:8080: {e}"))?;

        let metrics_enabled = match get("METRICS_ENABLED").as_deref() {
            None | Some("true" | "1") => true,
            Some("false" | "0") => false,
            Some(other) => {
                return Err(format!(
                    "METRICS_ENABLED must be true or false, got {other:?}"
                ));
            }
        };

        let client_ip_header = get("CLIENT_IP_HEADER");
        let rate_limit = RateLimit::from_env_value(
            "RATE_LIMIT_PER_MINUTE",
            get("RATE_LIMIT_PER_MINUTE").as_deref(),
            300,
            client_ip_header.as_deref(),
        )?;
        let auth_rate_limit = RateLimit::from_env_value(
            "AUTH_RATE_LIMIT_PER_MINUTE",
            get("AUTH_RATE_LIMIT_PER_MINUTE").as_deref(),
            10,
            client_ip_header.as_deref(),
        )?;

        let auth_issuer = get("AUTH_ISSUER");
        let default_locale = match get("DEFAULT_LOCALE") {
            Some(raw) => Locale::parse(&raw)
                .map_err(|e| format!("DEFAULT_LOCALE must look like `es` or `es-ES`: {e}"))?,
            None => Locale::parse("es").expect("valid locale"),
        };

        let database_url = get("DATABASE_URL");
        if let Some(url) = &database_url
            && !["postgres://", "postgresql://", "sqlite:"]
                .iter()
                .any(|p| url.starts_with(p))
        {
            // The URL may hold a password: never echo it.
            return Err(
                "DATABASE_URL must start with postgres://, postgresql:// or sqlite:".into(),
            );
        }

        Ok(Self {
            database_url,
            default_sqlite_file: PathBuf::from(format!("./data/{SERVICE}.db")),
            http_addr,
            telemetry: TelemetryConfig::from_lookup(SERVICE, &lookup),
            metrics_enabled,
            metrics_token: get("METRICS_TOKEN"),
            rate_limit,
            auth_rate_limit,
            auth_issuer_set: auth_issuer.is_some(),
            auth_issuer: auth_issuer
                .unwrap_or_else(|| format!("http://localhost:{}", http_addr.port())),
            auth_audience: get("AUTH_AUDIENCE").unwrap_or_else(|| SERVICE.to_owned()),
            auth_signing_key_pem: get("AUTH_SIGNING_KEY_PEM"),
            default_key_file: PathBuf::from(format!("./data/{SERVICE}.auth.key")),
            bootstrap_admin: bootstrap_admin(
                get("BOOTSTRAP_ADMIN_EMAIL"),
                lookup("BOOTSTRAP_ADMIN_PASSWORD").filter(|v| !v.is_empty()),
            )?,
            default_locale,
            s3: S3Config::from_lookup(&lookup)?,
            default_files_dir: PathBuf::from("./data/files"),
            smtp_url: get("SMTP_URL"),
            mail_from: get("MAIL_FROM"),
        })
    }
}

/// Both or neither. The password is taken as given (not trimmed): spaces
/// may be part of it. Errors never contain the values.
fn bootstrap_admin(
    email: Option<String>,
    password: Option<String>,
) -> Result<Option<BootstrapAdminConfig>, String> {
    match (email, password) {
        (None, None) => Ok(None),
        (Some(_), None) => {
            Err("BOOTSTRAP_ADMIN_EMAIL is set, so BOOTSTRAP_ADMIN_PASSWORD is required".into())
        }
        (None, Some(_)) => {
            Err("BOOTSTRAP_ADMIN_PASSWORD is set, so BOOTSTRAP_ADMIN_EMAIL is required".into())
        }
        (Some(email), Some(password)) => Ok(Some(BootstrapAdminConfig {
            email: Email::parse(&email)
                .map_err(|_| "BOOTSTRAP_ADMIN_EMAIL is not a valid email address".to_owned())?,
            password: PlainPassword::parse(password).map_err(|_| {
                format!(
                    "BOOTSTRAP_ADMIN_PASSWORD must be at least {} characters",
                    PlainPassword::MIN_LEN
                )
            })?,
        })),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn config(vars: &[(&str, &str)]) -> Result<Config, String> {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|name| vars.get(name).cloned())
    }

    fn error(vars: &[(&str, &str)]) -> String {
        match config(vars) {
            Ok(_) => panic!("{vars:?} should be rejected"),
            Err(e) => e,
        }
    }

    #[test]
    fn starts_with_nothing_set() {
        let c = config(&[]).unwrap();
        assert_eq!(c.database_url, None);
        assert_eq!(c.default_sqlite_file, PathBuf::from("./data/starter.db"));
        assert_eq!(c.http_addr.to_string(), "0.0.0.0:8080");
        assert_eq!(c.auth_issuer, "http://localhost:8080");
        assert!(!c.auth_issuer_set);
        assert_eq!(c.auth_audience, "starter");
        assert!(c.bootstrap_admin.is_none());
        assert!(c.metrics_enabled);
        assert!(c.rate_limit.is_enabled() && c.auth_rate_limit.is_enabled());
        assert_eq!(c.default_locale.as_str(), "es");
        assert!(c.s3.is_none());
    }

    #[test]
    fn blank_values_mean_unset() {
        let c = config(&[("DATABASE_URL", " "), ("BOOTSTRAP_ADMIN_EMAIL", "")]).unwrap();
        assert!(c.database_url.is_none() && c.bootstrap_admin.is_none());
    }

    #[test]
    fn bootstrap_admin_needs_both_variables() {
        let e = error(&[("BOOTSTRAP_ADMIN_EMAIL", "admin@starter.local")]);
        assert!(e.contains("BOOTSTRAP_ADMIN_PASSWORD"), "{e}");
        let e = error(&[("BOOTSTRAP_ADMIN_PASSWORD", "long enough password")]);
        assert!(e.contains("BOOTSTRAP_ADMIN_EMAIL"), "{e}");

        let c = config(&[
            ("BOOTSTRAP_ADMIN_EMAIL", " Admin@Starter.local "),
            ("BOOTSTRAP_ADMIN_PASSWORD", "long enough password"),
        ])
        .unwrap();
        let admin = c.bootstrap_admin.unwrap();
        assert_eq!(admin.email.as_str(), "admin@starter.local");
        assert_eq!(admin.password.expose(), "long enough password");
    }

    #[test]
    fn invalid_bootstrap_values_are_named_but_never_echoed() {
        let e = error(&[
            ("BOOTSTRAP_ADMIN_EMAIL", "not-an-email"),
            ("BOOTSTRAP_ADMIN_PASSWORD", "long enough password"),
        ]);
        assert!(
            e.contains("BOOTSTRAP_ADMIN_EMAIL") && !e.contains("not-an-email"),
            "{e}"
        );
        let e = error(&[
            ("BOOTSTRAP_ADMIN_EMAIL", "admin@starter.local"),
            ("BOOTSTRAP_ADMIN_PASSWORD", "short-pw"),
        ]);
        assert!(
            e.contains("BOOTSTRAP_ADMIN_PASSWORD") && !e.contains("short-pw"),
            "{e}"
        );
    }

    #[test]
    fn invalid_values_fail_with_the_variable_name() {
        for (name, value) in [
            ("HTTP_ADDR", "eighty"),
            ("METRICS_ENABLED", "yes please"),
            ("RATE_LIMIT_PER_MINUTE", "lots"),
            ("AUTH_RATE_LIMIT_PER_MINUTE", "1.5"),
            ("DEFAULT_LOCALE", "spanish"),
            ("DATABASE_URL", "mysql://user:secret@db/x"),
        ] {
            let e = error(&[(name, value)]);
            assert!(e.contains(name), "{name}: {e}");
            assert!(!e.contains("secret"), "never echo a URL: {e}");
        }
    }

    #[test]
    fn issuer_defaults_to_the_listening_port() {
        let c = config(&[("HTTP_ADDR", "127.0.0.1:9000")]).unwrap();
        assert_eq!(c.auth_issuer, "http://localhost:9000");
        let c = config(&[("AUTH_ISSUER", "https://starter.example.org")]).unwrap();
        assert!(c.auth_issuer_set);
        assert_eq!(c.auth_issuer, "https://starter.example.org");
    }
}
