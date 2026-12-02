-- Notes context (the starter's example).
CREATE TABLE notes (
    id         uuid PRIMARY KEY,
    owner_id   uuid NOT NULL,
    title      text NOT NULL,
    body       text NOT NULL,
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL
);
CREATE INDEX notes_owner_updated ON notes (owner_id, updated_at DESC);
CREATE INDEX notes_updated ON notes (updated_at DESC);
