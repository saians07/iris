-- Add migration script here
CREATE TABLE application.exchanges (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name VARCHAR(125) NOT NULL,
    slug VARCHAR(125) NOT NULL
);

CREATE UNIQUE INDEX exchange_slug_lower ON application.exchanges(lower(slug));
