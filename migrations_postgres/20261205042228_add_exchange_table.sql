-- Add migration script here
CREATE TABLE application.exchanges (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name VARCHAR(125) NOT NULL,
    slug VARCHAR(125) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,

);

CREATE UNIQUE INDEX exchange_slug_lower ON application.exchanges(lower(slug));
