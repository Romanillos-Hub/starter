//! The application, built over the adapters, and the token keys.
use std::sync::Arc;

use adapter::{
    password_hasher_argon2::PasswordHasherArgon2, random_bytes_os::RandomBytesOs,
    token_signer_ed25519::TokenSignerEd25519,
};
use app::{
    Application, IdentityOutputs, Outputs, access_token_signer::AccessTokenSigner,
    command::BootstrapAdmin, storage::FileStorage, token_issuer::TokenConfig,
};
use common::{
    auth::{Authenticator, JwtAuthenticator},
    clock::SystemClock,
};

use crate::{
    adapter::Adapters,
    config::{BootstrapAdminConfig, Config},
};

pub fn application(
    config: &Config,
    adapters: &Adapters,
    storage: Arc<dyn FileStorage>,
    auth: &Auth,
) -> Application {
    let mut tokens = TokenConfig::default();
    if let Some(secs) = config.test_access_token_ttl_secs {
        tracing::warn!(secs, "TEST_ACCESS_TOKEN_TTL_SECS is set: for tests only");
        tokens.access_ttl_secs = secs;
    }
    Application::new(Outputs {
        notes: adapters.notes.clone(),
        note_read: adapters.notes_read.clone(),
        files: adapters.files.clone(),
        file_read: adapters.files_read.clone(),
        organizations: adapters.organizations.clone(),
        organizations_read: adapters.organizations_read.clone(),
        activities: adapters.activities.clone(),
        activities_read: adapters.activities_read.clone(),
        storage,
        clock: Arc::new(SystemClock),
        identity: IdentityOutputs {
            users: adapters.users.clone(),
            refresh: adapters.refresh.clone(),
            hasher: Arc::new(PasswordHasherArgon2),
            signer: auth.signer.clone(),
            random: Arc::new(RandomBytesOs),
            tokens,
        },
    })
}

/// The token keys: the signer identity's grants use and the checker built
/// from its public key.
pub struct Auth {
    pub signer: Arc<dyn AccessTokenSigner>,
    /// For the HTTP port: one verifier of the public key, shared.
    pub authenticator: Arc<dyn Authenticator>,
    /// The token-signing key's bytes, from which other signing keys are
    /// derived (signed file links), so they need no secret of their own.
    pub link_secret: Vec<u8>,
}

/// The signing key from `AUTH_SIGNING_KEY_PEM` or the key file.
pub fn auth(config: &Config) -> anyhow::Result<Auth> {
    if !config.auth_issuer_set {
        tracing::warn!(issuer = %config.auth_issuer, "AUTH_ISSUER is not set; using a localhost issuer");
    }
    let signer = match &config.auth_signing_key_pem {
        Some(pem) => TokenSignerEd25519::from_private_key_pem(
            pem,
            &config.auth_issuer,
            &config.auth_audience,
        ),
        None => TokenSignerEd25519::load_or_generate(
            &config.default_key_file,
            &config.auth_issuer,
            &config.auth_audience,
        ),
    }
    .map_err(|e| anyhow::anyhow!("AUTH_SIGNING_KEY_PEM or the key file is not usable: {e}"))?;
    let link_secret = match &config.auth_signing_key_pem {
        Some(pem) => pem.as_bytes().to_vec(),
        None => std::fs::read(&config.default_key_file)?,
    };
    // APIs get the PUBLIC key only: they verify tokens, never mint them.
    let authenticator: Arc<dyn Authenticator> = Arc::new(JwtAuthenticator::new(
        signer.public_key_pem().as_bytes(),
        &config.auth_issuer,
        &config.auth_audience,
    )?);
    Ok(Auth {
        signer: Arc::new(signer),
        authenticator,
        link_secret,
    })
}

/// Create the first administrator, if configured (the `http` unit does it
/// at startup).
pub async fn bootstrap_admin(
    config: &Config,
    app: &Application,
    bootstrap: Option<BootstrapAdminConfig>,
) -> anyhow::Result<()> {
    if let Some(admin) = bootstrap {
        app.command
            .bootstrap_admin
            .handle(BootstrapAdmin {
                email: admin.email,
                password: admin.password,
                locale: config.default_locale.clone(),
            })
            .await?;
    }
    Ok(())
}
