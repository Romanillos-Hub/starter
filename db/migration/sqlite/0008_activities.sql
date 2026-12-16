-- What organizations plan, and who signs up. `title_sort` is the title
-- without accents or capitals: what the list is ordered by.
CREATE TABLE activities (
    id                  BLOB PRIMARY KEY,
    organization_id     BLOB NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    title               TEXT NOT NULL,
    title_sort          TEXT NOT NULL,
    starts_at           TEXT NOT NULL,
    ends_at             TEXT,
    places              INTEGER NOT NULL,
    places_taken        INTEGER NOT NULL,
    leader_id           BLOB,
    state               TEXT NOT NULL,
    cancellation_reason TEXT,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
) STRICT;
CREATE INDEX activities_by_start ON activities (organization_id, starts_at, id);
CREATE INDEX activities_by_title ON activities (organization_id, title_sort, id);
CREATE INDEX activities_leader ON activities (leader_id);

CREATE TABLE sign_ups (
    id              BLOB PRIMARY KEY,
    organization_id BLOB NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    activity_id     BLOB NOT NULL REFERENCES activities (id) ON DELETE CASCADE,
    participant_id  BLOB NOT NULL,
    user_id         BLOB NOT NULL,
    state           TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
) STRICT;
-- One confirmed sign-up per person; the cancelled ones stay as history.
CREATE UNIQUE INDEX sign_ups_one_per_person ON sign_ups (activity_id, user_id)
    WHERE state = 'confirmed';
CREATE INDEX sign_ups_user ON sign_ups (user_id, created_at DESC, id DESC);
CREATE INDEX sign_ups_activity ON sign_ups (activity_id, created_at DESC, id DESC);
CREATE INDEX sign_ups_participant ON sign_ups (participant_id);
