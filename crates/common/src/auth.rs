//! Who is acting. Every aggregate's policy takes an `Actor`, passed
//! explicitly to every repository call that touches it: authorization
//! cannot be forgotten if it is a parameter.
//!
//! With the `http` feature, the bearer-token side of the hub rule "every API
//! is an OAuth 2.0 resource server": `JwtAuthenticator` verifies an access
//! token offline with the issuer's PUBLIC key and `AuthActor` is the
//! extractor that makes a handler unreachable without one. The port
//! authenticates; it does not authorize (that is the domain policy's job).
use uuid::Uuid;

/// A person's id: the `sub` of their access token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserId(Uuid);

impl UserId {
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

/// The roles the business rules know. A role name never heard of grants
/// nothing: such a person is a plain member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Member,
    Admin,
}

impl Role {
    /// Role names are the wire contract with identity (token claims).
    /// Unknown names are ignored, and a user with no recognised role is a
    /// plain member: a role this service has never heard of must not grant
    /// anything.
    pub fn from_names(roles: &[String]) -> Self {
        if roles.iter().any(|r| r == "admin") {
            Self::Admin
        } else {
            Self::Member
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub id: UserId,
    pub role: Role,
}

#[cfg(feature = "http")]
pub use self::http::{AccessClaims, AuthActor, Authenticator, JwtAuthenticator};

#[cfg(feature = "http")]
mod http {
    use std::sync::Arc;

    use axum::{
        extract::{FromRef, FromRequestParts},
        http::{HeaderMap, header::AUTHORIZATION, request::Parts},
    };
    use jsonwebtoken::{Algorithm, DecodingKey, Validation};
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use super::{Actor, Role, UserId};
    use crate::error::ApiError;

    /// The seam between handlers and the identity provider. Handlers only
    /// see `AuthActor`, so how tokens are verified can change without
    /// touching them.
    #[async_trait::async_trait]
    pub trait Authenticator: Send + Sync {
        async fn authenticate(&self, headers: &HeaderMap) -> Option<Actor>;
    }

    /// Extractor: a handler that takes `AuthActor` cannot run
    /// unauthenticated. Works with any router state that can hand out the
    /// `Arc<dyn Authenticator>`.
    pub struct AuthActor(pub Actor);

    impl<S> FromRequestParts<S> for AuthActor
    where
        S: Send + Sync,
        Arc<dyn Authenticator>: FromRef<S>,
    {
        type Rejection = ApiError;

        async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
            let auth = Arc::<dyn Authenticator>::from_ref(state);
            auth.authenticate(&parts.headers)
                .await
                .map(AuthActor)
                .ok_or_else(ApiError::unauthenticated)
        }
    }

    /// Claims the hub's access tokens carry. `exp`, `iss` and `aud` are
    /// checked by the validator; they are listed so a token without them
    /// fails to parse.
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

    /// Verifies bearer JWTs offline with the issuer's PUBLIC key: no call to
    /// the identity service per request, and this service can never mint a
    /// token.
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
            // Pin ONE algorithm. Accepting whatever the token header claims
            // is the classic JWT vulnerability (alg confusion / "none").
            let mut validation = Validation::new(Algorithm::EdDSA);
            validation.set_issuer(&[issuer]);
            validation.set_audience(&[audience]);
            validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
            Ok(Self {
                key: DecodingKey::from_ed_pem(public_key_pem)?,
                validation,
            })
        }

        /// The claims of a valid token; `None` for any invalid one.
        pub fn verify(&self, token: &str) -> Option<AccessClaims> {
            match jsonwebtoken::decode::<AccessClaims>(token, &self.key, &self.validation) {
                Ok(data) => Some(data.claims),
                Err(e) => {
                    // Expected for expired tokens; useful when debugging clients.
                    tracing::debug!(error = %e, "rejected access token");
                    None
                }
            }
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
            let claims = self.verify(token)?;
            Some(Actor {
                id: UserId::from_uuid(claims.sub),
                role: Role::from_names(&claims.roles),
            })
        }
    }
}
