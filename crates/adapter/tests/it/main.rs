//! The adapter crate's one test binary: contract suites every backend
//! must pass, and the outbox path end to end.
mod file;
mod file_outbox;
mod identity;
mod note;
mod note_outbox;

use std::sync::Arc;

use adapter::{
    identity::IdentityMemoryStore,
    password_hasher::Argon2PasswordHasher,
    token_signer::{Ed25519TokenSigner, OsRandomBytes},
};
use app::identity::{IdentityOutputs, TokenConfig};

/// Identity's outputs for tests that never sign anyone in.
fn unused_identity() -> IdentityOutputs {
    let dir = tempfile::tempdir().unwrap();
    let signer =
        Ed25519TokenSigner::load_or_generate(&dir.path().join("auth.key"), "iss", "aud").unwrap();
    let store = Arc::new(IdentityMemoryStore::default());
    IdentityOutputs {
        users: store.clone(),
        refresh: store,
        hasher: Arc::new(Argon2PasswordHasher),
        signer: Arc::new(signer),
        random: Arc::new(OsRandomBytes),
        tokens: TokenConfig::default(),
    }
}
