-- Add migration script here
CREATE TABLE application.currencies (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name VARCHAR(60) NOT NULL,
    code VARCHAR(9) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
);

CREATE UNIQUE INDEX currency_code_name_lower ON application.currencies (code, name);
