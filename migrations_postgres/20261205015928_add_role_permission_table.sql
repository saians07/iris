-- Add migration script here
CREATE TABLE application.role_permissions (
    role_id       BIGINT REFERENCES application.roles(id) ON DELETE CASCADE,
    permission_id BIGINT REFERENCES application.permissions(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    PRIMARY KEY (role_id, permission_id),
);
