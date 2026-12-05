-- Add migration script here

CREATE TABLE application.user_roles (
    user_id UUID REFERENCES application.users(id) ON DELETE CASCADE,
    role_id UUID REFERENCES application.roles(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, role_id)
);
