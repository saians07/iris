-- Add migration script here
CREATE TABLE application.user_roles (
    user_id BIGINT REFERENCES application.users(id) ON DELETE CASCADE,
    role_id BIGINT REFERENCES application.roles(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    PRIMARY KEY (user_id, role_id)
);
