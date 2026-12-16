//! Which adapter implements each port, chosen from the configuration: the
//! repositories for the backend `DATABASE_URL` chose (one match, one arm
//! per backend, each between `db:<backend>` markers, `script/prune.sh`)
//! the file storage for `S3_BUCKET` and the mailer for `SMTP_URL`.
use std::sync::Arc;

use std::path::Path;

use adapter::{
    mailer::{MailerLog, MailerSmtp},
    storage::{S3Config, StorageLocal, StorageS3},
};
use app::{
    mailer::Mailer,
    query::{ActivityReadModel, FileReadModel, NoteReadModel, OrganizationReadModel},
    storage::{FileStorage, StorageError},
};
use common::outbox::{self, OutboxStore};

use crate::db::Db;
use domain::{
    activity::ActivityRepository,
    file::FileRepository,
    identity::{RefreshStore, UserStore},
    note::NoteRepository,
    organization::OrganizationRepository,
};
use tokio::sync::Notify;

/// Every adapter, for the backend `DATABASE_URL` chose. One arm per backend,
/// each between `db:<backend>` markers (`script/prune.sh`).
pub struct Adapters {
    pub users: Arc<dyn UserStore>,
    pub refresh: Arc<dyn RefreshStore>,
    pub notes: Arc<dyn NoteRepository>,
    pub notes_read: Arc<dyn NoteReadModel>,
    pub files: Arc<dyn FileRepository>,
    pub files_read: Arc<dyn FileReadModel>,
    pub organizations: Arc<dyn OrganizationRepository>,
    pub organizations_read: Arc<dyn OrganizationReadModel>,
    pub activities: Arc<dyn ActivityRepository>,
    pub activities_read: Arc<dyn ActivityReadModel>,
    pub outbox: Arc<dyn OutboxStore>,
}

impl Adapters {
    pub fn new(db: &Db, wake: &Arc<Notify>) -> Self {
        match db {
            // db:sqlite:begin
            Db::Sqlite(pool) => {
                use adapter::activity::ActivitySqliteRepository;
                use adapter::file::FileSqliteRepository;
                use adapter::identity::IdentitySqliteStore;
                use adapter::note::NoteSqliteRepository;
                use adapter::organization::OrganizationSqliteRepository;
                let identity = Arc::new(IdentitySqliteStore::new(pool.clone()));
                let notes = Arc::new(NoteSqliteRepository::new(pool.clone(), wake.clone()));
                let files = Arc::new(FileSqliteRepository::new(pool.clone(), wake.clone()));
                let organizations = Arc::new(OrganizationSqliteRepository::new(
                    pool.clone(),
                    wake.clone(),
                ));
                let activities =
                    Arc::new(ActivitySqliteRepository::new(pool.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    organizations: organizations.clone(),
                    organizations_read: organizations,
                    activities: activities.clone(),
                    activities_read: activities,
                    outbox: Arc::new(outbox::OutboxSqliteStore(pool.clone())),
                }
            }
            // db:sqlite:end
            // db:postgres:begin
            Db::Postgres(pool) => {
                use adapter::activity::ActivityPostgresRepository;
                use adapter::file::FilePostgresRepository;
                use adapter::identity::IdentityPostgresStore;
                use adapter::note::NotePostgresRepository;
                use adapter::organization::OrganizationPostgresRepository;
                let identity = Arc::new(IdentityPostgresStore::new(pool.clone()));
                let notes = Arc::new(NotePostgresRepository::new(pool.clone(), wake.clone()));
                let files = Arc::new(FilePostgresRepository::new(pool.clone(), wake.clone()));
                let organizations = Arc::new(OrganizationPostgresRepository::new(
                    pool.clone(),
                    wake.clone(),
                ));
                let activities =
                    Arc::new(ActivityPostgresRepository::new(pool.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    organizations: organizations.clone(),
                    organizations_read: organizations,
                    activities: activities.clone(),
                    activities_read: activities,
                    outbox: Arc::new(outbox::OutboxPostgresStore(pool.clone())),
                }
            }
            // db:postgres:end
            // db:libsql:begin
            Db::Libsql(database) => {
                use adapter::activity::ActivityLibsqlRepository;
                use adapter::file::FileLibsqlRepository;
                use adapter::identity::IdentityLibsqlStore;
                use adapter::note::NoteLibsqlRepository;
                use adapter::organization::OrganizationLibsqlRepository;
                // One Database (one HTTP client) for the whole app.
                let identity = Arc::new(IdentityLibsqlStore::new(database.clone()));
                let notes = Arc::new(NoteLibsqlRepository::new(database.clone(), wake.clone()));
                let files = Arc::new(FileLibsqlRepository::new(database.clone(), wake.clone()));
                let organizations = Arc::new(OrganizationLibsqlRepository::new(
                    database.clone(),
                    wake.clone(),
                ));
                let activities = Arc::new(ActivityLibsqlRepository::new(
                    database.clone(),
                    wake.clone(),
                ));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    organizations: organizations.clone(),
                    organizations_read: organizations,
                    activities: activities.clone(),
                    activities_read: activities,
                    outbox: Arc::new(outbox::OutboxLibsqlStore(database.clone())),
                }
            } // db:libsql:end
        }
    }
}

/// The hub rule for file storage, mirroring `DATABASE_URL`: S3 when
/// configured, otherwise a local folder whose path is logged.
pub fn storage(
    s3: Option<&S3Config>,
    default_dir: &Path,
) -> Result<Arc<dyn FileStorage>, StorageError> {
    if let Some(config) = s3 {
        tracing::info!(backend = "s3", endpoint = %config.endpoint, bucket = %config.bucket, "file storage ready");
        Ok(Arc::new(StorageS3::new(config)?))
    } else {
        tracing::warn!(
            backend = "local", dir = %default_dir.display(),
            "S3_BUCKET is not set; storing files in a local folder"
        );
        Ok(Arc::new(StorageLocal::new(default_dir)?))
    }
}

/// The hub rule for email, mirroring `DATABASE_URL`: SMTP when `SMTP_URL` is set
/// (`MAIL_FROM` is then required), otherwise emails are logged instead of
/// sent, and startup says so.
///
/// Call it from inside the tokio runtime (the SMTP connection pool starts a
/// background task).
pub fn mailer(smtp_url: Option<&str>, mail_from: Option<&str>) -> Result<Arc<dyn Mailer>, String> {
    if let Some(url) = smtp_url.map(str::trim).filter(|u| !u.is_empty()) {
        let from = mail_from.ok_or("SMTP_URL is set, so MAIL_FROM is required")?;
        let mailer = MailerSmtp::new(url, from)?;
        // Never log the URL: it contains the password.
        tracing::info!(transport = "smtp", "outbound email ready");
        Ok(Arc::new(mailer))
    } else {
        tracing::warn!("SMTP_URL is not set; emails will be logged, not sent");
        Ok(Arc::new(MailerLog))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Building the SMTP connection pool needs a tokio runtime, as in `main`.
    #[tokio::test]
    async fn the_mailer_follows_smtp_url() {
        assert!(mailer(None, None).is_ok(), "no SMTP_URL: log-only mailer");
        assert!(mailer(Some(""), None).is_ok());
        let err = mailer(Some("smtp://u:p@localhost:1025"), None)
            .err()
            .unwrap();
        assert!(err.contains("MAIL_FROM"));
        let err = mailer(Some("http://u:secret@host"), Some("Hub <hub@example.es>"))
            .err()
            .unwrap();
        assert!(
            !err.contains("secret"),
            "config errors must not echo credentials"
        );
        assert!(mailer(Some("smtp://localhost:1025"), Some("Hub <hub@example.es>")).is_ok());
    }
}
