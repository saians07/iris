-- Add migration script here
CREATE TABLE application.role_permissions (
    role_id       UUID REFERENCES application.roles(id) ON DELETE CASCADE,
    permission_id UUID REFERENCES application.permissions(id) ON DELETE CASCADE,
    PRIMARY KEY (role_id, permission_id)
);
