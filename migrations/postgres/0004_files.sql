-- Files context (the starter's example of uploads). The bytes are in file
-- storage under files/<id>/<blob_id>; this table holds the facts.
CREATE TABLE files (
    id           uuid PRIMARY KEY,
    owner_id     uuid NOT NULL,
    name         text NOT NULL,
    content_type text NOT NULL,
    size         bigint NOT NULL CHECK (size > 0),
    blob_id      uuid NOT NULL,
    uploaded_at  timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL
);
CREATE INDEX files_owner_updated ON files (owner_id, updated_at DESC);
CREATE INDEX files_updated ON files (updated_at DESC);
