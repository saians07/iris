CREATE TABLE application.refresh_tokens (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id    BIGINT      NOT NULL REFERENCES application.users(id),
    family_id  TEXT        NOT NULL REFERENCES application.refresh_families(id),
    token      TEXT        NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX refresh_tokens_token_key ON application.refresh_tokens(token);
CREATE INDEX        refresh_tokens_user_id_idx ON application.refresh_tokens(user_id);
CREATE INDEX        refresh_tokens_family_id_idx ON application.refresh_tokens(family_id);
