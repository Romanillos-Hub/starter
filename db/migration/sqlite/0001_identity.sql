CREATE TABLE identity_users (
    id            BLOB PRIMARY KEY,
    email         TEXT NOT NULL UNIQUE,   -- stored normalised (lowercase)
    locale        TEXT NOT NULL,          -- `es` or `es-ES`: language of emails sent to the user
    password_hash TEXT NOT NULL,          -- PHC string (argon2id)
    disabled      INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE identity_roles (
    name TEXT PRIMARY KEY
) STRICT;

CREATE TABLE identity_user_roles (
    user_id BLOB NOT NULL REFERENCES identity_users (id) ON DELETE CASCADE,
    role    TEXT NOT NULL REFERENCES identity_roles (name),
    PRIMARY KEY (user_id, role)
) STRICT;

-- Only the SHA-256 of a refresh token is stored: a database leak does not
-- leak usable tokens. `family` links every token descended from one login.
CREATE TABLE identity_refresh_tokens (
    token_hash BLOB PRIMARY KEY,
    family     BLOB NOT NULL,
    user_id    BLOB NOT NULL REFERENCES identity_users (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL,          -- unix seconds
    used_at    INTEGER                    -- set when rotated; kept to detect reuse
) STRICT;
CREATE INDEX identity_refresh_family ON identity_refresh_tokens (family);
CREATE INDEX identity_refresh_user ON identity_refresh_tokens (user_id);
