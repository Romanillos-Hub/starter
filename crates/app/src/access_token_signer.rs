//! The access token port: who signs the JWTs the grants hand out
//! (`adapter::token_signer_ed25519`).
use domain::{BoxError, identity::User};

pub trait AccessTokenSigner: Send + Sync {
    /// A signed JWT for `user`, valid from `now` for `ttl` seconds.
    fn sign(&self, user: &User, now: i64, ttl: i64) -> Result<String, BoxError>;
}
