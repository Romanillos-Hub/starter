use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use domain::{
    UserId,
    identity::{
        Consumed, Email, IdentityError, Locale, NextRefreshToken, RefreshRecord, RefreshStore,
        RoleName, User, UserStore,
    },
};

pub struct IdentityPostgresStore {
    pool: PgPool,
}

impl IdentityPostgresStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn load(
        &self,
        row: Option<(Uuid, String, String, String, bool)>,
    ) -> Result<Option<User>, IdentityError> {
        let Some((id, email, locale, hash, disabled)) = row else {
            return Ok(None);
        };
        let roles: Vec<(String,)> =
            sqlx::query_as("SELECT role FROM identity_user_roles WHERE user_id = $1")
                .bind(id)
                .fetch_all(&self.pool)
                .await
                .map_err(IdentityError::infra)?;
        let roles = roles
            .iter()
            .map(|(r,)| RoleName::parse(r))
            .collect::<Result<_, _>>();
        Ok(Some(User::rehydrate(
            UserId::from_uuid(id),
            Email::parse(&email).map_err(IdentityError::infra)?,
            Locale::parse(&locale).map_err(IdentityError::infra)?,
            hash,
            roles.map_err(IdentityError::infra)?,
            disabled,
        )))
    }
}

#[async_trait::async_trait]
impl UserStore for IdentityPostgresStore {
    async fn create(&self, user: &User) -> Result<(), IdentityError> {
        let mut tx = self.pool.begin().await.map_err(IdentityError::infra)?;
        sqlx::query(
            "INSERT INTO identity_users (id, email, locale, password_hash, disabled)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(user.id().as_uuid())
        .bind(user.email().as_str())
        .bind(user.locale().as_str())
        .bind(user.password_hash())
        .bind(user.is_disabled())
        .execute(&mut *tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => IdentityError::EmailTaken,
            _ => IdentityError::infra(e),
        })?;
        for role in user.roles() {
            sqlx::query("INSERT INTO identity_roles (name) VALUES ($1) ON CONFLICT DO NOTHING")
                .bind(role.as_str())
                .execute(&mut *tx)
                .await
                .map_err(IdentityError::infra)?;
            sqlx::query("INSERT INTO identity_user_roles (user_id, role) VALUES ($1, $2)")
                .bind(user.id().as_uuid())
                .bind(role.as_str())
                .execute(&mut *tx)
                .await
                .map_err(IdentityError::infra)?;
        }
        tx.commit().await.map_err(IdentityError::infra)
    }

    async fn by_email(&self, email: &Email) -> Result<Option<User>, IdentityError> {
        let row = sqlx::query_as(
            "SELECT id, email, locale, password_hash, disabled FROM identity_users WHERE email = $1",
        )
        .bind(email.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(IdentityError::infra)?;
        self.load(row).await
    }

    async fn by_id(&self, id: UserId) -> Result<Option<User>, IdentityError> {
        let row = sqlx::query_as(
            "SELECT id, email, locale, password_hash, disabled FROM identity_users WHERE id = $1",
        )
        .bind(id.as_uuid())
        .fetch_optional(&self.pool)
        .await
        .map_err(IdentityError::infra)?;
        self.load(row).await
    }
}

#[async_trait::async_trait]
impl RefreshStore for IdentityPostgresStore {
    async fn insert(&self, record: &RefreshRecord) -> Result<(), IdentityError> {
        sqlx::query(
            "INSERT INTO identity_refresh_tokens (token_hash, family, user_id, expires_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(&record.token_hash)
        .bind(record.family)
        .bind(record.user_id.as_uuid())
        .bind(record.expires_at)
        .execute(&self.pool)
        .await
        .map_err(IdentityError::infra)?;
        Ok(())
    }

    async fn rotate(
        &self,
        token_hash: &[u8],
        next: &NextRefreshToken,
        now: i64,
    ) -> Result<Consumed, IdentityError> {
        let mut tx = self.pool.begin().await.map_err(IdentityError::infra)?;
        lock_tokens_of_its_user(&mut tx, token_hash).await?;
        // A statement of its own, after the lock: it sees what the one that
        // held it before did.
        let row: Option<(Uuid, Uuid, i64, Option<i64>)> = sqlx::query_as(
            "SELECT family, user_id, expires_at, used_at FROM identity_refresh_tokens
              WHERE token_hash = $1",
        )
        .bind(token_hash)
        .fetch_optional(&mut *tx)
        .await
        .map_err(IdentityError::infra)?;

        let outcome = match row {
            None => Consumed::Unknown,
            Some((family, _, _, Some(_))) => {
                sqlx::query("DELETE FROM identity_refresh_tokens WHERE family = $1")
                    .bind(family)
                    .execute(&mut *tx)
                    .await
                    .map_err(IdentityError::infra)?;
                Consumed::Reused
            }
            Some((_, _, expires_at, None)) if expires_at <= now => Consumed::Unknown,
            Some((family, user_id, _, None)) => {
                sqlx::query(
                    "UPDATE identity_refresh_tokens SET used_at = $1 WHERE token_hash = $2",
                )
                .bind(now)
                .bind(token_hash)
                .execute(&mut *tx)
                .await
                .map_err(IdentityError::infra)?;
                sqlx::query(
                    "INSERT INTO identity_refresh_tokens (token_hash, family, user_id, expires_at)
                     VALUES ($1, $2, $3, $4)",
                )
                .bind(&next.token_hash)
                .bind(family)
                .bind(user_id)
                .bind(next.expires_at)
                .execute(&mut *tx)
                .await
                .map_err(IdentityError::infra)?;
                Consumed::Rotated {
                    user_id: UserId::from_uuid(user_id),
                    family,
                }
            }
        };
        tx.commit().await.map_err(IdentityError::infra)?;
        Ok(outcome)
    }

    async fn revoke_user(&self, user_id: UserId) -> Result<(), IdentityError> {
        let mut tx = self.pool.begin().await.map_err(IdentityError::infra)?;
        sqlx::query("SELECT 1 FROM identity_users WHERE id = $1 FOR NO KEY UPDATE")
            .bind(user_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(IdentityError::infra)?;
        sqlx::query("DELETE FROM identity_refresh_tokens WHERE user_id = $1")
            .bind(user_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(IdentityError::infra)?;
        tx.commit().await.map_err(IdentityError::infra)
    }

    async fn revoke_family(&self, token_hash: &[u8]) -> Result<(), IdentityError> {
        let mut tx = self.pool.begin().await.map_err(IdentityError::infra)?;
        lock_tokens_of_its_user(&mut tx, token_hash).await?;
        sqlx::query(
            "DELETE FROM identity_refresh_tokens WHERE family IN
               (SELECT family FROM identity_refresh_tokens WHERE token_hash = $1)",
        )
        .bind(token_hash)
        .execute(&mut *tx)
        .await
        .map_err(IdentityError::infra)?;
        tx.commit().await.map_err(IdentityError::infra)
    }
}

/// Rotations and revocations of one user's tokens take turns, on the user's
/// row. Locking the token is not enough: a `DELETE` of its family does not see
/// the token a rotation is inserting, and would leave it alive. `NO KEY`, so
/// that a login elsewhere (an insert that refers to the user) does not wait.
async fn lock_tokens_of_its_user(
    tx: &mut Transaction<'_, Postgres>,
    token_hash: &[u8],
) -> Result<(), IdentityError> {
    sqlx::query(
        "SELECT 1 FROM identity_users WHERE id =
           (SELECT user_id FROM identity_refresh_tokens WHERE token_hash = $1)
         FOR NO KEY UPDATE",
    )
    .bind(token_hash)
    .execute(&mut **tx)
    .await
    .map_err(IdentityError::infra)?;
    Ok(())
}
