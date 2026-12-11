-- Files context (the starter's example of uploads). The bytes are in file
-- storage under files/<id>/<blob_id>; this table holds the facts.
-- Timestamps are RFC 3339 UTC text with a fixed six-digit fraction, so they
-- sort correctly as text.
CREATE TABLE files (
    id           BLOB PRIMARY KEY,
    owner_id     BLOB NOT NULL,
    name         TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size         INTEGER NOT NULL CHECK (size > 0),
    blob_id      BLOB NOT NULL,
    uploaded_at  TEXT NOT NULL,
    updated_at   TEXT NOT NULL
) STRICT;
CREATE INDEX files_owner_updated ON files (owner_id, updated_at DESC);
CREATE INDEX files_updated ON files (updated_at DESC);
