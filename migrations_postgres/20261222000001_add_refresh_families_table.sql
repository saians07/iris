CREATE TABLE application.refresh_families (
    id         TEXT        PRIMARY KEY,
    user_id    BIGINT      NOT NULL REFERENCES application.users(id),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX refresh_families_user_id_idx ON application.refresh_families(user_id);
