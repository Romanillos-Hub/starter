//! The password hashing port. An outbound dependency that involves secrets
//! is a trait, so tests can control it and the algorithm can be replaced in
//! one place (`adapter::password_hasher_argon2`).
use std::sync::Arc;

use domain::identity::{IdentityError, PlainPassword};

pub trait PasswordHasher: Send + Sync {
    fn hash(&self, password: &str) -> String;
    fn verify(&self, password: &str, hash: &str) -> bool;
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
