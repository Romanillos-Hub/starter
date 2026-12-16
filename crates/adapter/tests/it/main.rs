//! The adapter crate's one test binary: contract suites every backend
//! must pass, and the outbox path end to end.
mod activity;
mod file;
mod file_outbox;
mod identity;
mod note;
mod note_outbox;
mod organization;

use std::sync::Arc;

use adapter::{
    identity::IdentityMemoryStore, password_hasher_argon2::PasswordHasherArgon2,
    random_bytes_os::RandomBytesOs, token_signer_ed25519::TokenSignerEd25519,
};
use app::{IdentityOutputs, token_issuer::TokenConfig};

/// Identity's outputs for tests that never sign anyone in.
fn unused_identity() -> IdentityOutputs {
    let dir = tempfile::tempdir().unwrap();
    let signer =
        TokenSignerEd25519::load_or_generate(&dir.path().join("auth.key"), "iss", "aud").unwrap();
    let store = Arc::new(IdentityMemoryStore::default());
    IdentityOutputs {
        users: store.clone(),
        refresh: store,
        hasher: Arc::new(PasswordHasherArgon2),
        signer: Arc::new(signer),
        random: Arc::new(RandomBytesOs),
        tokens: TokenConfig::default(),
    }
}
