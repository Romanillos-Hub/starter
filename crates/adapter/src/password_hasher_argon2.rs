//! Password hashing: Argon2id through the vetted `password-auth` crate.
//! Nothing here is hand-rolled cryptography.
use app::password_hasher::PasswordHasher;

/// Argon2id with the `password-auth` crate's recommended parameters.
pub struct PasswordHasherArgon2;

impl PasswordHasher for PasswordHasherArgon2 {
    fn hash(&self, password: &str) -> String {
        password_auth::generate_hash(password)
    }
    fn verify(&self, password: &str, hash: &str) -> bool {
        password_auth::verify_password(password, hash).is_ok()
    }
}
