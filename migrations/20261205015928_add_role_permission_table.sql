-- Add migration script here
CREATE TABLE application.role_permissions (
    role_id       BIGINT REFERENCES application.roles(id) ON DELETE CASCADE,
    permission_id BIGINT REFERENCES application.permissions(id) ON DELETE CASCADE,
    PRIMARY KEY (role_id, permission_id)
);
