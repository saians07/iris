-- Add migration script here
CREATE TABLE application.audit_logs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event VARCHAR(526) NOT NULL,
    ref_id BIGINT NOT NULL,
    actor_id BIGINT REFERENCES application.users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
)
