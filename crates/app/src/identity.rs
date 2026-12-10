//! What identity's commands and query share: the outputs they need (the
//! dependencies that involve secrets or time are traits, so tests can
//! control them and the algorithms can be replaced in one place), the token
//! settings, and the token issuer both grants use. The operations
//! themselves live one per file in `command/` and `query/`.
use std::sync::Arc;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use common::clock::Clock;
use domain::{
    BoxError,
    identity::{IdentityError, PlainPassword, RefreshRecord, RefreshStore, User, UserStore},
};

pub trait PasswordHasher: Send + Sync {
    fn hash(&self, password: &str) -> String;
    fn verify(&self, password: &str, hash: &str) -> bool;
}

pub trait AccessTokenSigner: Send + Sync {
    /// A signed JWT for `user`, valid from `now` for `ttl` seconds.
    fn sign(&self, user: &User, now: i64, ttl: i64) -> Result<String, BoxError>;
}

pub trait RandomBytes: Send + Sync {
    fn fill(&self, buf: &mut [u8]);
}

#[derive(Debug, Clone)]
pub struct TokenConfig {
    /// Short: a disabled user or a changed role only takes full effect when
    /// the access token expires, because APIs verify it offline.
    pub access_ttl_secs: i64,
    pub refresh_ttl_secs: i64,
}

impl Default for TokenConfig {
    fn default() -> Self {
        Self {
            access_ttl_secs: 10 * 60,
            refresh_ttl_secs: 30 * 24 * 60 * 60,
        }
    }
}

/// What the token endpoint returns. Not `Debug`: it is all secrets.
pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
}

/// The role `bootstrap_admin` grants. What it permits is each context's
/// decision; by hub convention `admin` may see and change everything.
pub const ADMIN_ROLE: &str = "admin";

/// What identity is built over (part of `crate::Outputs`).
pub struct IdentityOutputs {
    pub users: Arc<dyn UserStore>,
    pub refresh: Arc<dyn RefreshStore>,
    pub hasher: Arc<dyn PasswordHasher>,
    pub signer: Arc<dyn AccessTokenSigner>,
    pub random: Arc<dyn RandomBytes>,
    pub tokens: TokenConfig,
}

/// Mints a token pair and stores the refresh token's hash. Shared by the
/// password and refresh grants.
pub(crate) struct TokenIssuer {
    pub(crate) refresh: Arc<dyn RefreshStore>,
    pub(crate) signer: Arc<dyn AccessTokenSigner>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn RandomBytes>,
    pub(crate) config: TokenConfig,
}

impl TokenIssuer {
    pub(crate) async fn issue(
        &self,
        user: &User,
        family: Uuid,
    ) -> Result<TokenPair, IdentityError> {
        let now = self.clock.now().unix_timestamp();
        let mut raw = [0u8; 32];
        self.random.fill(&mut raw);
        let refresh_token = URL_SAFE_NO_PAD.encode(raw);

        self.refresh
            .insert(&RefreshRecord {
                token_hash: hash_token(&refresh_token),
                family,
                user_id: user.id(),
                expires_at: now + self.config.refresh_ttl_secs,
            })
            .await?;
        let access_token = self
            .signer
            .sign(user, now, self.config.access_ttl_secs)
            .map_err(IdentityError::Infra)?;
        Ok(TokenPair {
            access_token,
            refresh_token,
            expires_in: self.config.access_ttl_secs,
        })
    }
}

/// Password hashing is CPU-heavy by design; keep it off the async workers.
pub(crate) async fn hash_off_thread(
    hasher: &Arc<dyn PasswordHasher>,
    password: PlainPassword,
) -> Result<String, IdentityError> {
    let hasher = hasher.clone();
    tokio::task::spawn_blocking(move || hasher.hash(password.expose()))
        .await
        .map_err(IdentityError::infra)
}

pub(crate) async fn verify_off_thread(
    hasher: &Arc<dyn PasswordHasher>,
    password: String,
    hash: String,
) -> Result<bool, IdentityError> {
    let hasher = hasher.clone();
    tokio::task::spawn_blocking(move || hasher.verify(&password, &hash))
        .await
        .map_err(IdentityError::infra)
}

/// Refresh tokens are 256 random bits, so a plain SHA-256 is enough to store
/// them safely (no salt or slow hash needed, unlike passwords).
pub(crate) fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}
