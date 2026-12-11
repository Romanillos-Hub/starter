CREATE TABLE identity_users (
    id            uuid PRIMARY KEY,
    email         text NOT NULL UNIQUE,
    locale        text NOT NULL,          -- `es` or `es-ES`: language of emails sent to the user
    password_hash text NOT NULL,
    disabled      boolean NOT NULL DEFAULT false
);

CREATE TABLE identity_roles (
    name text PRIMARY KEY
);

CREATE TABLE identity_user_roles (
    user_id uuid NOT NULL REFERENCES identity_users (id) ON DELETE CASCADE,
    role    text NOT NULL REFERENCES identity_roles (name),
    PRIMARY KEY (user_id, role)
);

CREATE TABLE identity_refresh_tokens (
    token_hash bytea PRIMARY KEY,
    family     uuid NOT NULL,
    user_id    uuid NOT NULL REFERENCES identity_users (id) ON DELETE CASCADE,
    expires_at bigint NOT NULL,
    used_at    bigint
);
CREATE INDEX identity_refresh_family ON identity_refresh_tokens (family);
CREATE INDEX identity_refresh_user ON identity_refresh_tokens (user_id);
