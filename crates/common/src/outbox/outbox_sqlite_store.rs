//! Outbox store on SQLite: `json_each` stands in for an array parameter.
use sqlx::SqlitePool;
use uuid::Uuid;

use super::OutboxStore;
use crate::messaging::{BoxError, Envelope};

pub struct OutboxSqliteStore(pub SqlitePool);

#[async_trait::async_trait]
impl OutboxStore for OutboxSqliteStore {
    async fn pending(
        &self,
        handler: &str,
        events: &[&str],
        limit: i64,
    ) -> Result<Vec<Envelope>, BoxError> {
        let names = serde_json::to_string(events).expect("event names serialize");
        let rows: Vec<(Uuid, String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT o.id, o.name, o.payload, o.correlation_id, o.traceparent
               FROM outbox o
              WHERE o.name IN (SELECT value FROM json_each(?1))
                AND NOT EXISTS (SELECT 1 FROM outbox_handled h
                                 WHERE h.event_id = o.id AND h.handler = ?2)
              ORDER BY o.seq
              LIMIT ?3",
        )
        .bind(names)
        .bind(handler)
        .bind(limit)
        .fetch_all(&self.0)
        .await?;
        rows.into_iter()
            .map(|(id, name, payload, correlation_id, traceparent)| {
                let payload = serde_json::from_str(&payload)?;
                Ok::<_, BoxError>(Envelope {
                    id,
                    name,
                    payload,
                    correlation_id,
                    traceparent,
                })
            })
            .collect()
    }

    async fn mark(
        &self,
        event_id: Uuid,
        handler: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), BoxError> {
        sqlx::query(
            "INSERT INTO outbox_handled (event_id, handler, status, error) VALUES (?, ?, ?, ?)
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
