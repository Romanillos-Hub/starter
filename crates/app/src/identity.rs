//! Identity's use cases, behind one facade (`Identity`): they RETURN data
//! (tokens), which is why they are not commands. One file per operation
//! (`identity/<operation>.rs`). The dependencies that involve secrets or time are traits so
//! tests can control them and so the algorithms can be replaced in one place.
use std::sync::Arc;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use uuid::Uuid;

mod bootstrap_admin;
mod create_user;
mod me;
mod password_grant;
mod refresh_grant;
mod revoke;
mod revoke_all;

pub use self::{bootstrap_admin::BootstrapAdmin, create_user::CreateUser, me::Me};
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

pub struct Identity {
    users: Arc<dyn UserStore>,
    refresh: Arc<dyn RefreshStore>,
    hasher: Arc<dyn PasswordHasher>,
    signer: Arc<dyn AccessTokenSigner>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn RandomBytes>,
    config: TokenConfig,
    /// Hash of a throwaway password, verified against when the email is
    /// unknown so that "no such user" takes as long as "wrong password".
    decoy_hash: String,
}

impl Identity {
    pub fn new(
        users: Arc<dyn UserStore>,
        refresh: Arc<dyn RefreshStore>,
        hasher: Arc<dyn PasswordHasher>,
        signer: Arc<dyn AccessTokenSigner>,
        clock: Arc<dyn Clock>,
        random: Arc<dyn RandomBytes>,
        config: TokenConfig,
    ) -> Self {
        let decoy_hash = hasher.hash("decoy password, never a real credential");
        Self {
            users,
            refresh,
            hasher,
            signer,
            clock,
            random,
            config,
            decoy_hash,
        }
    }

    async fn issue(&self, user: &User, family: Uuid) -> Result<TokenPair, IdentityError> {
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

    // Password hashing is CPU-heavy by design; keep it off the async workers.
    async fn hash_off_thread(&self, password: PlainPassword) -> Result<String, IdentityError> {
        let hasher = self.hasher.clone();
        tokio::task::spawn_blocking(move || hasher.hash(password.expose()))
            .await
            .map_err(IdentityError::infra)
    }

    async fn verify_off_thread(
        &self,
        password: String,
        hash: String,
    ) -> Result<bool, IdentityError> {
        let hasher = self.hasher.clone();
        tokio::task::spawn_blocking(move || hasher.verify(&password, &hash))
            .await
            .map_err(IdentityError::infra)
    }
}

/// Refresh tokens are 256 random bits, so a plain SHA-256 is enough to store
/// them safely (no salt or slow hash needed, unlike passwords).
pub(crate) fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}
