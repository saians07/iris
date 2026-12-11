-- Add migration script here
CREATE TABLE application.permissions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    action TEXT NOT NULL UNIQUE
)
