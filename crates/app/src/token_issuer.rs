//! The token issuer both OAuth grants use: it mints an access + refresh
//! token pair and stores the refresh token's hash. With it, the token
//! settings and what the grants return.
use std::sync::Arc;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{access_token_signer::AccessTokenSigner, random_bytes::RandomBytes};
use common::clock::Clock;
use domain::identity::{IdentityError, NextRefreshToken, RefreshRecord, RefreshStore, User};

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

/// Mints token pairs. Shared by the password and refresh grants.
pub(crate) struct TokenIssuer {
    pub(crate) refresh: Arc<dyn RefreshStore>,
    pub(crate) signer: Arc<dyn AccessTokenSigner>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn RandomBytes>,
    pub(crate) config: TokenConfig,
}

impl TokenIssuer {
    /// The first pair of a new login: its refresh token starts a family.
    pub(crate) async fn issue(&self, user: &User) -> Result<TokenPair, IdentityError> {
        let (refresh_token, stored) = self.new_refresh_token();
        self.refresh
            .insert(&RefreshRecord {
                token_hash: stored.token_hash,
                family: Uuid::now_v7(),
                user_id: user.id(),
                expires_at: stored.expires_at,
            })
            .await?;
        self.pair(user, refresh_token)
    }

    /// A refresh token and what is stored about it.
    pub(crate) fn new_refresh_token(&self) -> (String, NextRefreshToken) {
        let mut raw = [0u8; 32];
        self.random.fill(&mut raw);
        let token = URL_SAFE_NO_PAD.encode(raw);
        let stored = NextRefreshToken {
            token_hash: hash_token(&token),
            expires_at: self.clock.now().unix_timestamp() + self.config.refresh_ttl_secs,
        };
        (token, stored)
    }

    /// The answer of both grants, once the refresh token is stored.
    pub(crate) fn pair(
        &self,
        user: &User,
        refresh_token: String,
    ) -> Result<TokenPair, IdentityError> {
        let now = self.clock.now().unix_timestamp();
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

/// Refresh tokens are 256 random bits, so a plain SHA-256 is enough to store
/// them safely (no salt or slow hash needed, unlike passwords).
pub(crate) fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}
