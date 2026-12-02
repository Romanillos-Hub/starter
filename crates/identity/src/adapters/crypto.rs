//! The security-sensitive primitives, each a thin wrapper over a vetted
//! crate. Nothing here is hand-rolled cryptography.
use std::{
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use ed25519_dalek::{
    SigningKey,
    pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, spki::der::pem::LineEnding},
};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    app::{AccessTokenSigner, AccessTokenVerifier, Clock, PasswordHasher, RandomBytes},
    domain::{BoxError, User, UserId},
};

/// Argon2id with the `password-auth` crate's recommended parameters.
pub struct Argon2Hasher;

impl PasswordHasher for Argon2Hasher {
    fn hash(&self, password: &str) -> String {
        password_auth::generate_hash(password)
    }
    fn verify(&self, password: &str, hash: &str) -> bool {
        password_auth::verify_password(password, hash).is_ok()
    }
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> i64 {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        i64::try_from(secs).unwrap_or(i64::MAX)
    }
}

/// The operating system's CSPRNG.
pub struct OsRandom;

impl RandomBytes for OsRandom {
    fn fill(&self, buf: &mut [u8]) {
        getrandom::fill(buf).expect("the OS random source is unavailable");
    }
}

/// The claims every hub API expects (see the reference crate's
/// `ports/http/auth.rs`, which verifies exactly these).
#[derive(Debug, Serialize, Deserialize)]
pub struct AccessClaims {
    pub sub: Uuid,
    pub roles: Vec<String>,
    pub iat: i64,
    pub exp: i64,
    pub iss: String,
    pub aud: String,
}

/// Signs access tokens with Ed25519. APIs verify with `public_key_pem()`
/// and can never mint a token themselves.
pub struct EdDsaSigner {
    key: EncodingKey,
    public_key_pem: String,
    issuer: String,
    audience: String,
}

impl EdDsaSigner {
    /// `pem` may also be written on one line with `\n` escapes, which is how
    /// a deployment's env file (one `KEY=value` per line) carries it.
    pub fn from_private_key_pem(pem: &str, issuer: &str, audience: &str) -> Result<Self, BoxError> {
        let pem = &pem.trim().replace("\\n", "\n");
        let signing = SigningKey::from_pkcs8_pem(pem)?;
        Ok(Self {
            key: EncodingKey::from_ed_pem(pem.as_bytes())?,
            public_key_pem: signing.verifying_key().to_public_key_pem(LineEnding::LF)?,
            issuer: issuer.to_owned(),
            audience: audience.to_owned(),
        })
    }

    /// The hub's "clone and run" default, mirroring the SQLite file: if no
    /// key is configured, create one next to the database and say so.
    /// Deployments should set the key explicitly (`AUTH_SIGNING_KEY_PEM`).
    pub fn load_or_generate(path: &Path, issuer: &str, audience: &str) -> Result<Self, BoxError> {
        if !path.exists() {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed)?;
            let pem = SigningKey::from_bytes(&seed).to_pkcs8_pem(LineEnding::LF)?;
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.open(path)?.write_all(pem.as_bytes())?;
            tracing::warn!(
                file = %path.display(),
                "no token signing key configured; generated a new one"
            );
        }
        Self::from_private_key_pem(&std::fs::read_to_string(path)?, issuer, audience)
    }

    pub fn public_key_pem(&self) -> &str {
        &self.public_key_pem
    }

    /// A verifier for the tokens this signer issues (public key only).
    pub fn verifier(&self) -> Result<EdDsaVerifier, BoxError> {
        EdDsaVerifier::new(&self.public_key_pem, &self.issuer, &self.audience)
    }
}

/// Verifies access tokens with the PUBLIC key, exactly like the other
/// contexts' HTTP ports do: one pinned algorithm, `exp`, `iss`, `aud` and
/// `sub` required.
pub struct EdDsaVerifier {
    key: DecodingKey,
    validation: Validation,
}

impl EdDsaVerifier {
    pub fn new(public_key_pem: &str, issuer: &str, audience: &str) -> Result<Self, BoxError> {
        // Pinned: accepting whatever algorithm the token header names is the
        // classic JWT vulnerability (alg confusion, "none").
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.set_issuer(&[issuer]);
        validation.set_audience(&[audience]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        Ok(Self {
            key: DecodingKey::from_ed_pem(public_key_pem.as_bytes())?,
            validation,
        })
    }
}

impl AccessTokenVerifier for EdDsaVerifier {
    fn verify(&self, access_token: &str) -> Option<UserId> {
        match jsonwebtoken::decode::<AccessClaims>(access_token, &self.key, &self.validation) {
            Ok(data) => Some(UserId::from_uuid(data.claims.sub)),
            Err(e) => {
                tracing::debug!(error = %e, "rejected access token");
                None
            }
        }
    }
}

impl AccessTokenSigner for EdDsaSigner {
    fn sign(&self, user: &User, now: i64, ttl: i64) -> Result<String, BoxError> {
        let claims = AccessClaims {
            sub: user.id().as_uuid(),
            roles: user.roles().iter().map(|r| r.as_str().to_owned()).collect(),
            iat: now,
            exp: now + ttl,
            iss: self.issuer.clone(),
            aud: self.audience.clone(),
        };
        Ok(jsonwebtoken::encode(
            &Header::new(Algorithm::EdDSA),
            &claims,
            &self.key,
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pem() -> String {
        SigningKey::from_bytes(&[7u8; 32])
            .to_pkcs8_pem(LineEnding::LF)
            .unwrap()
            .to_string()
    }

    #[test]
    fn a_key_written_on_one_line_with_escapes_is_the_same_key() {
        let multi = EdDsaSigner::from_private_key_pem(&pem(), "iss", "aud").unwrap();
        let one_line = pem().trim().replace('\n', "\\n");
        assert!(!one_line.contains('\n'));
        let single = EdDsaSigner::from_private_key_pem(&one_line, "iss", "aud").unwrap();
        assert_eq!(multi.public_key_pem(), single.public_key_pem());
    }
}
