//! Identity context: who the users are, which roles they hold, the OAuth 2.0
//! token endpoint that turns credentials into JWT access tokens, sign-out
//! (`/oauth/revoke`), `GET /api/me`, and the first-admin bootstrap.
//!
//! Other contexts never import this crate's types. They receive a JWT,
//! verify it with the public key (`adapters::crypto::EdDsaSigner::public_key_pem`)
//! and read `sub` and `roles` from its claims.
//!
//! This context is deliberately lighter than a core one: no aggregate with
//! an update closure, no events, and its use cases RETURN data (tokens).
//! Authentication is the standard example of where CQRS does not fit.
//! The layering and the "invalid values cannot exist" rule still apply.
pub mod adapters;
pub mod app;
pub mod domain;
pub mod ports;
