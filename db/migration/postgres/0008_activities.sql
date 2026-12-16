-- What organizations plan, and who signs up. `title_sort` is the title
-- without accents or capitals: what the list is ordered by.
CREATE TABLE activities (
    id                  uuid PRIMARY KEY,
    organization_id     uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    title               text NOT NULL,
    title_sort          text COLLATE "C" NOT NULL,
    starts_at           timestamptz NOT NULL,
    ends_at             timestamptz,
    places              bigint NOT NULL,
    places_taken        bigint NOT NULL,
    leader_id           uuid,
    state               text NOT NULL,
    cancellation_reason text,
    created_at          timestamptz NOT NULL,
    updated_at          timestamptz NOT NULL
);
CREATE INDEX activities_by_start ON activities (organization_id, starts_at, id);
CREATE INDEX activities_by_title ON activities (organization_id, title_sort, id);
CREATE INDEX activities_leader ON activities (leader_id);

CREATE TABLE sign_ups (
    id              uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    activity_id     uuid NOT NULL REFERENCES activities (id) ON DELETE CASCADE,
    participant_id  uuid NOT NULL,
    user_id         uuid NOT NULL,
    state           text NOT NULL,
    created_at      timestamptz NOT NULL,
    updated_at      timestamptz NOT NULL
);
-- One confirmed sign-up per person; the cancelled ones stay as history.
CREATE UNIQUE INDEX sign_ups_one_per_person ON sign_ups (activity_id, user_id)
    WHERE state = 'confirmed';
CREATE INDEX sign_ups_user ON sign_ups (user_id, created_at DESC, id DESC);
CREATE INDEX sign_ups_activity ON sign_ups (activity_id, created_at DESC, id DESC);
CREATE INDEX sign_ups_participant ON sign_ups (participant_id);
