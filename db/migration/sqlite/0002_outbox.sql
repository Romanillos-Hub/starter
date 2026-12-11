-- Transactional outbox (hub kit). Written in the same transaction as the aggregate.
CREATE TABLE outbox (
    seq            INTEGER PRIMARY KEY AUTOINCREMENT,
    id             BLOB NOT NULL UNIQUE,
    name           TEXT NOT NULL,
    payload        TEXT NOT NULL,
    correlation_id TEXT,
    traceparent    TEXT,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

-- One row per (event, handler) once that handler is done with the event:
-- status 'done' or 'dead' (retries exhausted; needs a human).
CREATE TABLE outbox_handled (
    event_id   BLOB NOT NULL,
    handler    TEXT NOT NULL,
    status     TEXT NOT NULL,
    error      TEXT,
    handled_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (event_id, handler)
) STRICT;
