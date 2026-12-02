//! Use cases. The dependencies that involve secrets or time are traits so
//! tests can control them and so the algorithms can be replaced in one place.
use std::sync::Arc;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domain::{
    BoxError, Consumed, Email, IdentityError, Locale, PlainPassword, RefreshRecord, RefreshStore,
    RoleName, User, UserId, UserStore,
};

pub trait PasswordHasher: Send + Sync {
    fn hash(&self, password: &str) -> String;
    fn verify(&self, password: &str, hash: &str) -> bool;
}

pub trait AccessTokenSigner: Send + Sync {
    /// A signed JWT for `user`, valid from `now` for `ttl` seconds.
    fn sign(&self, user: &User, now: i64, ttl: i64) -> Result<String, BoxError>;
}

pub trait Clock: Send + Sync {
    /// Unix seconds.
    fn now(&self) -> i64;
}

pub trait RandomBytes: Send + Sync {
    fn fill(&self, buf: &mut [u8]);
}

/// Checks an access token the way every hub API does (signature, pinned
/// algorithm, expiry, issuer, audience) and says whose it is. Used by the
/// identity context's own JSON API (`GET /api/me`); other contexts have
/// their own verifier in their HTTP port.
pub trait AccessTokenVerifier: Send + Sync {
    /// `None` for anything that is not a currently valid token.
    fn verify(&self, access_token: &str) -> Option<UserId>;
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

pub struct CreateUser {
    pub id: UserId,
    pub email: Email,
    /// From the admin's form or the service's `DEFAULT_LOCALE`.
    pub locale: Locale,
    pub password: PlainPassword,
    pub roles: Vec<RoleName>,
}

/// Startup bootstrap of the first administrator (`BOOTSTRAP_ADMIN_EMAIL`,
/// `BOOTSTRAP_ADMIN_PASSWORD`; the server's config reads them).
pub struct BootstrapAdmin {
    pub email: Email,
    pub password: PlainPassword,
    /// The service's `DEFAULT_LOCALE`.
    pub locale: Locale,
}

/// The role `bootstrap_admin` grants. What it permits is each context's
/// decision; by hub convention `admin` may see and change everything.
pub const ADMIN_ROLE: &str = "admin";

/// What `GET /api/me` shows: the caller as stored now, not as the token
/// remembers them.
#[derive(Debug, Clone, PartialEq)]
pub struct Me {
    pub id: UserId,
    pub email: Email,
    pub roles: Vec<RoleName>,
}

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

    /// Admin operation. There is no self-service sign-up yet; call this from
    /// a CLI subcommand or a startup bootstrap.
    #[tracing::instrument(name = "identity.create_user", skip_all, err, fields(user_id = %cmd.id.as_uuid()))]
    pub async fn create_user(&self, cmd: CreateUser) -> Result<(), IdentityError> {
        let hash = self.hash_off_thread(cmd.password).await?;
        self.users
            .create(&User::new(cmd.id, cmd.email, cmd.locale, hash, cmd.roles))
            .await
    }

    /// OAuth 2.0 `grant_type=password`.
    #[tracing::instrument(name = "identity.password_grant", skip_all, err)]
    pub async fn password_grant(
        &self,
        username: &str,
        password: String,
    ) -> Result<TokenPair, IdentityError> {
        // An unparseable email is simply an unknown user.
        let user = match Email::parse(username) {
            Ok(email) => self.users.by_email(&email).await?,
            Err(_) => None,
        };
        let hash = user
            .as_ref()
            .map_or(self.decoy_hash.clone(), |u| u.password_hash().to_owned());
        let matches = self.verify_off_thread(password, hash).await?;

        match user {
            Some(user) if matches && !user.is_disabled() => {
                self.issue(&user, Uuid::now_v7()).await // a new login starts a new family
            }
            _ => Err(IdentityError::InvalidCredentials),
        }
    }

    /// OAuth 2.0 `grant_type=refresh_token`, with rotation: every refresh
    /// token works once and is replaced by a new one.
    #[tracing::instrument(name = "identity.refresh_grant", skip_all, err)]
    pub async fn refresh_grant(&self, refresh_token: &str) -> Result<TokenPair, IdentityError> {
        let consumed = self
            .refresh
            .consume(&hash_token(refresh_token), self.clock.now())
            .await?;
        let (user_id, family) = match consumed {
            Consumed::Rotated { user_id, family } => (user_id, family),
            Consumed::Reused => {
                tracing::warn!("refresh token reuse detected; token family revoked");
                return Err(IdentityError::InvalidRefreshToken);
            }
            Consumed::Unknown => return Err(IdentityError::InvalidRefreshToken),
        };
        // Re-read the user: roles and the disabled flag are refreshed here.
        match self.users.by_id(user_id).await? {
            Some(user) if !user.is_disabled() => self.issue(&user, family).await,
            _ => {
                self.refresh.revoke_user(user_id).await?;
                Err(IdentityError::InvalidRefreshToken)
            }
        }
    }

    /// Log out everywhere. Access tokens already issued stay valid until
    /// they expire; that is the trade-off of offline-verifiable JWTs.
    pub async fn revoke_all(&self, user_id: UserId) -> Result<(), IdentityError> {
        self.refresh.revoke_user(user_id).await
    }

    /// Sign-out, `POST /oauth/revoke` (RFC 7009): the refresh token and
    /// every token descended from the same login stop working. Other logins
    /// (another device) are untouched. Unknown, expired and already revoked
    /// tokens are not an error (RFC 7009 section 2.2), so the answer gives
    /// away nothing about the token. Access tokens already issued stay valid
    /// until they expire (at most `access_ttl_secs`): APIs verify them
    /// offline and never ask this context.
    #[tracing::instrument(name = "identity.revoke", skip_all, err)]
    pub async fn revoke(&self, refresh_token: &str) -> Result<(), IdentityError> {
        self.refresh.revoke_family(&hash_token(refresh_token)).await
    }

    /// Create the first administrator at startup, if no user has that email
    /// yet. Idempotent: an existing user (admin or not) is left exactly as
    /// it is, and its password is never reset. Returns whether a user was
    /// created.
    #[tracing::instrument(name = "identity.bootstrap_admin", skip_all, err)]
    pub async fn bootstrap_admin(&self, cmd: BootstrapAdmin) -> Result<bool, IdentityError> {
        if self.users.by_email(&cmd.email).await?.is_some() {
            return Ok(false);
        }
        let id = UserId::generate();
        let created = self
            .create_user(CreateUser {
                id,
                email: cmd.email,
                locale: cmd.locale,
                password: cmd.password,
                roles: vec![RoleName::parse(ADMIN_ROLE)?],
            })
            .await;
        match created {
            Ok(()) => {
                // Never the password, and not the email either: logs travel.
                tracing::warn!(
                    user_id = %id.as_uuid(),
                    "created the bootstrap admin user from BOOTSTRAP_ADMIN_EMAIL; \
                     change its password and unset BOOTSTRAP_ADMIN_PASSWORD"
                );
                Ok(true)
            }
            // Another replica created it between our read and our write.
            Err(IdentityError::EmailTaken) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The caller of `GET /api/me`. `None` when the user no longer exists or
    /// is disabled: a still-unexpired token must not reveal their account.
    #[tracing::instrument(name = "identity.me", skip_all, err)]
    pub async fn me(&self, user_id: UserId) -> Result<Option<Me>, IdentityError> {
        Ok(self
            .users
            .by_id(user_id)
            .await?
            .filter(|u| !u.is_disabled())
            .map(|u| Me {
                id: u.id(),
                email: u.email().clone(),
                roles: u.roles().to_vec(),
            }))
    }

    async fn issue(&self, user: &User, family: Uuid) -> Result<TokenPair, IdentityError> {
        let now = self.clock.now();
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
fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}
