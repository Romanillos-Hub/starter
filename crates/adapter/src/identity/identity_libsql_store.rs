//! The identity store on libSQL over HTTP (Bunny Database, libsql-server).
//! Same SQL and schema as the SQLite store (it applies the SQLite
//! migrations); the client is the `libsql` crate. Write transactions are
//! interactive over HTTP and start with `BEGIN IMMEDIATE`, as on SQLite.

use libsql::{Connection, Transaction, TransactionBehavior, params};
use uuid::Uuid;

use domain::{
    UserId,
    identity::{
        Consumed, Email, IdentityError, Locale, NextRefreshToken, RefreshRecord, RefreshStore,
        RoleName, User, UserStore,
    },
};

pub struct IdentityLibsqlStore {
    db: std::sync::Arc<libsql::Database>,
}

fn is_unique_violation(e: &libsql::Error) -> bool {
    // Hrana reports SQLite's message; there is no typed constraint code.
    e.to_string().contains("UNIQUE constraint failed")
}

fn uuid(row: &libsql::Row, idx: i32) -> Result<Uuid, IdentityError> {
    let bytes: Vec<u8> = row.get(idx).map_err(IdentityError::infra)?;
    Uuid::from_slice(&bytes).map_err(IdentityError::infra)
}

fn blob(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

/// Commit on `Ok`, roll back on `Err`. Explicit, because dropping a remote
/// transaction only rolls back on a best-effort background task.
async fn finish<T>(tx: Transaction, result: Result<T, IdentityError>) -> Result<T, IdentityError> {
    match result {
        Ok(value) => {
            tx.commit().await.map_err(IdentityError::infra)?;
            Ok(value)
        }
        Err(e) => {
            let _ = tx.rollback().await;
            Err(e)
        }
    }
}

impl IdentityLibsqlStore {
    pub fn new(db: std::sync::Arc<libsql::Database>) -> Self {
        Self { db }
    }

    /// A connection for one operation: free, it shares the `Database`'s HTTP
    /// client (the `libsql-remote-pooled` fork).
    fn conn(&self) -> Result<Connection, IdentityError> {
        self.db.connect().map_err(IdentityError::infra)
    }

    async fn begin(&self) -> Result<Transaction, IdentityError> {
        self.conn()?
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await
            .map_err(IdentityError::infra)
    }

    async fn user_where(
        &self,
        clause: &str,
        value: libsql::Value,
    ) -> Result<Option<User>, IdentityError> {
        let conn = self.conn()?;
        let mut rows = conn
            .query(
                &format!(
                    "SELECT id, email, locale, password_hash, disabled FROM identity_users WHERE {clause}"
                ),
                [value],
            )
            .await
            .map_err(IdentityError::infra)?;
        let Some(row) = rows.next().await.map_err(IdentityError::infra)? else {
            return Ok(None);
        };
        let id = uuid(&row, 0)?;
        let email: String = row.get(1).map_err(IdentityError::infra)?;
        let locale: String = row.get(2).map_err(IdentityError::infra)?;
        let hash: String = row.get(3).map_err(IdentityError::infra)?;
        let disabled: i64 = row.get(4).map_err(IdentityError::infra)?;
        drop(rows);

        let mut roles = Vec::new();
        let mut rows = conn
            .query(
                "SELECT role FROM identity_user_roles WHERE user_id = ?1",
                [blob(id)],
            )
            .await
            .map_err(IdentityError::infra)?;
        while let Some(row) = rows.next().await.map_err(IdentityError::infra)? {
            let role: String = row.get(0).map_err(IdentityError::infra)?;
            roles.push(RoleName::parse(&role).map_err(IdentityError::infra)?);
        }
        Ok(Some(User::rehydrate(
            UserId::from_uuid(id),
            Email::parse(&email).map_err(IdentityError::infra)?,
            Locale::parse(&locale).map_err(IdentityError::infra)?,
            hash,
            roles,
            disabled != 0,
        )))
    }

    async fn insert_user(tx: &Transaction, user: &User) -> Result<(), IdentityError> {
        tx.execute(
            "INSERT INTO identity_users (id, email, locale, password_hash, disabled)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                blob(user.id().as_uuid()),
                user.email().as_str(),
                user.locale().as_str(),
                user.password_hash(),
                i64::from(user.is_disabled())
            ],
        )
        .await
        .map_err(|e| {
            if is_unique_violation(&e) {
                IdentityError::EmailTaken
            } else {
                IdentityError::infra(e)
            }
        })?;
        for role in user.roles() {
            tx.execute(
                "INSERT INTO identity_roles (name) VALUES (?1) ON CONFLICT DO NOTHING",
                [role.as_str()],
            )
            .await
            .map_err(IdentityError::infra)?;
            tx.execute(
                "INSERT INTO identity_user_roles (user_id, role) VALUES (?1, ?2)",
                params![blob(user.id().as_uuid()), role.as_str()],
            )
            .await
            .map_err(IdentityError::infra)?;
        }
        Ok(())
    }

    /// Alone, or in the transaction of a rotation.
    async fn insert_token(conn: &Connection, record: &RefreshRecord) -> Result<(), IdentityError> {
        conn.execute(
            "INSERT INTO identity_refresh_tokens (token_hash, family, user_id, expires_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                record.token_hash.clone(),
                blob(record.family),
                blob(record.user_id.as_uuid()),
                record.expires_at
            ],
        )
        .await
        .map_err(IdentityError::infra)?;
        Ok(())
    }

    async fn rotate_in(
        tx: &Transaction,
        token_hash: &[u8],
        next: &NextRefreshToken,
        now: i64,
    ) -> Result<Consumed, IdentityError> {
        let mut rows = tx
            .query(
                "SELECT family, user_id, expires_at, used_at FROM identity_refresh_tokens
                  WHERE token_hash = ?1",
                [token_hash.to_vec()],
            )
            .await
            .map_err(IdentityError::infra)?;
        let row = match rows.next().await.map_err(IdentityError::infra)? {
            None => None,
            Some(row) => Some((
                uuid(&row, 0)?,
                uuid(&row, 1)?,
                row.get::<i64>(2).map_err(IdentityError::infra)?,
                row.get::<Option<i64>>(3).map_err(IdentityError::infra)?,
            )),
        };
        drop(rows);

        Ok(match row {
            None => Consumed::Unknown,
            Some((family, _, _, Some(_))) => {
                tx.execute(
                    "DELETE FROM identity_refresh_tokens WHERE family = ?1",
                    [blob(family)],
                )
                .await
                .map_err(IdentityError::infra)?;
                Consumed::Reused
            }
            Some((_, _, expires_at, None)) if expires_at <= now => Consumed::Unknown,
            Some((family, user_id, _, None)) => {
                tx.execute(
                    "UPDATE identity_refresh_tokens SET used_at = ?1 WHERE token_hash = ?2",
                    params![now, token_hash.to_vec()],
                )
                .await
                .map_err(IdentityError::infra)?;
                let user_id = UserId::from_uuid(user_id);
                let next = RefreshRecord {
                    token_hash: next.token_hash.clone(),
                    family,
                    user_id,
                    expires_at: next.expires_at,
                };
                Self::insert_token(tx, &next).await?;
                Consumed::Rotated { user_id, family }
            }
        })
    }
}

#[async_trait::async_trait]
impl UserStore for IdentityLibsqlStore {
    async fn create(&self, user: &User) -> Result<(), IdentityError> {
        let tx = self.begin().await?;
        let result = Self::insert_user(&tx, user).await;
        finish(tx, result).await
    }

    async fn by_email(&self, email: &Email) -> Result<Option<User>, IdentityError> {
        self.user_where("email = ?1", email.as_str().into()).await
    }

    async fn by_id(&self, id: UserId) -> Result<Option<User>, IdentityError> {
        self.user_where("id = ?1", blob(id.as_uuid()).into()).await
    }
}

#[async_trait::async_trait]
impl RefreshStore for IdentityLibsqlStore {
    async fn insert(&self, record: &RefreshRecord) -> Result<(), IdentityError> {
        Self::insert_token(&self.conn()?, record).await
    }

    async fn rotate(
        &self,
        token_hash: &[u8],
        next: &NextRefreshToken,
        now: i64,
    ) -> Result<Consumed, IdentityError> {
        // The write lock is taken before reading, so two refreshes with the
        // same token cannot both see it as unused, and nobody revokes the
        // family between the reading and the new token.
        let tx = self.begin().await?;
        let result = Self::rotate_in(&tx, token_hash, next, now).await;
        finish(tx, result).await
    }

    async fn revoke_user(&self, user_id: UserId) -> Result<(), IdentityError> {
        self.conn()?
            .execute(
                "DELETE FROM identity_refresh_tokens WHERE user_id = ?1",
                [blob(user_id.as_uuid())],
            )
            .await
            .map_err(IdentityError::infra)?;
        Ok(())
    }

    async fn revoke_family(&self, token_hash: &[u8]) -> Result<(), IdentityError> {
        // One statement, so it is atomic on its own.
        self.conn()?
            .execute(
                "DELETE FROM identity_refresh_tokens WHERE family IN
                   (SELECT family FROM identity_refresh_tokens WHERE token_hash = ?1)",
                [token_hash.to_vec()],
            )
            .await
            .map_err(IdentityError::infra)?;
        Ok(())
    }
}
