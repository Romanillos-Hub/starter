//! Outbox store on Postgres: `jsonb` payloads and `= ANY($1)`.
use sqlx::PgPool;
use uuid::Uuid;

use super::OutboxStore;
use crate::messaging::{BoxError, Envelope};

pub struct OutboxPostgresStore(pub PgPool);

#[async_trait::async_trait]
impl OutboxStore for OutboxPostgresStore {
    async fn pending(
        &self,
        handler: &str,
        events: &[&str],
        limit: i64,
    ) -> Result<Vec<Envelope>, BoxError> {
        let names: Vec<String> = events.iter().map(|s| (*s).to_owned()).collect();
        let rows: Vec<(
            Uuid,
            String,
            serde_json::Value,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT o.id, o.name, o.payload, o.correlation_id, o.traceparent
               FROM outbox o
              WHERE o.name = ANY($1)
                AND NOT EXISTS (SELECT 1 FROM outbox_handled h
                                 WHERE h.event_id = o.id AND h.handler = $2)
              ORDER BY o.seq
              LIMIT $3",
        )
        .bind(names)
        .bind(handler)
        .bind(limit)
        .fetch_all(&self.0)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, name, payload, correlation_id, traceparent)| Envelope {
                    id,
                    name,
                    payload,
                    correlation_id,
                    traceparent,
                },
            )
            .collect())
    }

    async fn mark(
        &self,
        event_id: Uuid,
        handler: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), BoxError> {
        sqlx::query(
            "INSERT INTO outbox_handled (event_id, handler, status, error) VALUES ($1, $2, $3, $4)
             ON CONFLICT (event_id, handler) DO NOTHING",
        )
        .bind(event_id)
        .bind(handler)
        .bind(status)
        .bind(error)
        .execute(&self.0)
        .await?;
        Ok(())
    }
}
