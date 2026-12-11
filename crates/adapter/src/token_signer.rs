//! Access tokens: Ed25519-signed JWTs (`jsonwebtoken`, `ed25519-dalek`),
//! and the OS random source the refresh tokens and new keys come from.
//! Nothing here is hand-rolled cryptography.
use std::{io::Write, path::Path};

use ed25519_dalek::{
    SigningKey,
    pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, spki::der::pem::LineEnding},
};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use app::identity::{AccessTokenSigner, RandomBytes};
use domain::{BoxError, identity::User};

/// The claims every hub API expects (`common::auth::JwtAuthenticator`
/// verifies exactly these).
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
pub struct Ed25519TokenSigner {
    key: EncodingKey,
    public_key_pem: String,
    issuer: String,
    audience: String,
}

impl Ed25519TokenSigner {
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
}

impl AccessTokenSigner for Ed25519TokenSigner {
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

/// The operating system's CSPRNG.
pub struct OsRandomBytes;

impl RandomBytes for OsRandomBytes {
    fn fill(&self, buf: &mut [u8]) {
        getrandom::fill(buf).expect("the OS random source is unavailable");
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
        let multi = Ed25519TokenSigner::from_private_key_pem(&pem(), "iss", "aud").unwrap();
        let one_line = pem().trim().replace('\n', "\\n");
        assert!(!one_line.contains('\n'));
        let single = Ed25519TokenSigner::from_private_key_pem(&one_line, "iss", "aud").unwrap();
        assert_eq!(multi.public_key_pem(), single.public_key_pem());
    }
}
