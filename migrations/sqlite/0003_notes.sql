-- Notes context (the starter's example). Timestamps are RFC 3339 UTC text
-- with a fixed six-digit fraction, so they sort correctly as text.
CREATE TABLE notes (
    id         BLOB PRIMARY KEY,
    owner_id   BLOB NOT NULL,
    title      TEXT NOT NULL,
    body       TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX notes_owner_updated ON notes (owner_id, updated_at DESC);
CREATE INDEX notes_updated ON notes (updated_at DESC);
