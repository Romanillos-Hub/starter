//! Outbox store on libSQL over HTTP. Same SQL as SQLite (libSQL is SQLite),
//! through the `libsql` client instead of sqlx.
use std::sync::Arc;

use uuid::Uuid;

use super::OutboxStore;
use crate::messaging::{BoxError, Envelope};

pub struct OutboxLibsqlStore(pub Arc<libsql::Database>);

#[async_trait::async_trait]
impl OutboxStore for OutboxLibsqlStore {
    async fn pending(
        &self,
        handler: &str,
        events: &[&str],
        limit: i64,
    ) -> Result<Vec<Envelope>, BoxError> {
        let names = serde_json::to_string(events).expect("event names serialize");
        let conn = self.0.connect()?;
        let mut rows = conn
            .query(
                "SELECT o.id, o.name, o.payload, o.correlation_id, o.traceparent
                   FROM outbox o
                  WHERE o.name IN (SELECT value FROM json_each(?1))
                    AND NOT EXISTS (SELECT 1 FROM outbox_handled h
                                     WHERE h.event_id = o.id AND h.handler = ?2)
                  ORDER BY o.seq
                  LIMIT ?3",
                libsql::params![names, handler, limit],
            )
            .await?;
        let mut envelopes = Vec::new();
        while let Some(row) = rows.next().await? {
            envelopes.push(Envelope {
                id: Uuid::from_slice(&row.get::<Vec<u8>>(0)?)?,
                name: row.get(1)?,
                payload: serde_json::from_str(&row.get::<String>(2)?)?,
                correlation_id: row.get(3)?,
                traceparent: row.get(4)?,
            });
        }
        Ok(envelopes)
    }

    async fn mark(
        &self,
        event_id: Uuid,
        handler: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), BoxError> {
        self.0
            .connect()?
            .execute(
                "INSERT INTO outbox_handled (event_id, handler, status, error) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (event_id, handler) DO NOTHING",
                libsql::params![event_id.as_bytes().to_vec(), handler, status, error],
            )
            .await?;
        Ok(())
    }
}
