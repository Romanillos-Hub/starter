//! Authentication for the HTTP port: turn a request into an `Actor`.
//!
//! Hub rule: every API is an OAuth 2.0 resource server. Clients send
//! `Authorization: Bearer <JWT access token>`; this module verifies the token
//! and reads the caller's identity and roles from its claims. Issuing tokens
//! (login, refresh, the OAuth flow) is the identity service's job, not this
//! port's.
//!
//! The port authenticates; it does not authorize. Whether this actor may
//! touch a given note is decided by the domain policy, called from the
//! repository.
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, header::AUTHORIZATION, request::Parts},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{ApiError, HttpState};
use crate::domain::{Actor, Role, UserId};

/// The seam between handlers and the identity provider. Handlers only see
/// `AuthActor`, so how tokens are verified can change without touching them.
#[async_trait::async_trait]
pub trait Authenticator: Send + Sync {
    async fn authenticate(&self, headers: &HeaderMap) -> Option<Actor>;
}

/// Extractor: a handler that takes `AuthActor` cannot run unauthenticated.
/// The actor then travels to the app layer as an ordinary struct field.
pub struct AuthActor(pub Actor);

impl FromRequestParts<HttpState> for AuthActor {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &HttpState) -> Result<Self, ApiError> {
        state
            .auth
            .authenticate(&parts.headers)
            .await
            .map(AuthActor)
            .ok_or_else(ApiError::unauthenticated)
    }
}

/// Claims the hub's access tokens carry. `exp`, `iss` and `aud` are checked
/// by the validator; they are listed so a token without them fails to parse.
#[derive(Debug, Serialize, Deserialize)]
pub struct AccessClaims {
    /// The user's id.
    pub sub: Uuid,
    /// Role names from the identity service's RBAC tables.
    pub roles: Vec<String>,
    pub exp: u64,
    pub iss: String,
    pub aud: String,
}

/// Verifies bearer JWTs offline with the issuer's PUBLIC key: no call to the
/// identity service per request, and this service can never mint a token.
pub struct JwtAuthenticator {
    key: DecodingKey,
    validation: Validation,
}

impl JwtAuthenticator {
    /// `public_key_pem`: the identity service's Ed25519 public key.
    /// `issuer` / `audience`: a token must name both exactly, so a token
    /// issued for another hub project is rejected here.
    pub fn new(
        public_key_pem: &[u8],
        issuer: &str,
        audience: &str,
    ) -> Result<Self, jsonwebtoken::errors::Error> {
        // Pin ONE algorithm. Accepting whatever the token header claims is
        // the classic JWT vulnerability (alg confusion / "none").
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.set_issuer(&[issuer]);
        validation.set_audience(&[audience]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        Ok(Self {
            key: DecodingKey::from_ed_pem(public_key_pem)?,
            validation,
        })
    }
}

#[async_trait::async_trait]
impl Authenticator for JwtAuthenticator {
    async fn authenticate(&self, headers: &HeaderMap) -> Option<Actor> {
        let token = headers
            .get(AUTHORIZATION)?
            .to_str()
            .ok()?
            .strip_prefix("Bearer ")?;
        let claims = match jsonwebtoken::decode::<AccessClaims>(token, &self.key, &self.validation)
        {
            Ok(data) => data.claims,
            Err(e) => {
                // Expected for expired tokens; useful when debugging clients.
                tracing::debug!(error = %e, "rejected access token");
                return None;
            }
        };
        Some(Actor {
            id: UserId::from_uuid(claims.sub),
            role: role_from(&claims.roles),
        })
    }
}

/// Role names are the wire contract with the identity context; the domain
/// `Role` is this context's own idea of what they mean. Unknown names are
/// ignored, and a user with no recognised role is a plain member: a role
/// this service has never heard of must not grant anything.
fn role_from(roles: &[String]) -> Role {
    if roles.iter().any(|r| r == "admin") {
        Role::Admin
    } else {
        Role::Member
    }
}
