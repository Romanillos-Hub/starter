-- Transactional outbox (hub kit). Written in the same transaction as the aggregate.
CREATE TABLE outbox (
    seq            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id             uuid NOT NULL UNIQUE,
    name           text NOT NULL,
    payload        jsonb NOT NULL,
    correlation_id text,
    traceparent    text,
    created_at     timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE outbox_handled (
    event_id   uuid NOT NULL,
    handler    text NOT NULL,
    status     text NOT NULL,
    error      text,
    handled_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (event_id, handler)
);
