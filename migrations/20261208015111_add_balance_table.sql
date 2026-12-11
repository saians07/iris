-- Add migration script here
CREATE TABLE application.balances (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    currency_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE,
    total NUMERIC(36, 18) NOT NULL DEFAULT 0,
    available NUMERIC(36, 18) NOT NULL DEFAULT 0,
    frozen NUMERIC(36, 18) NOT NULL DEFAULT 0,
    reserved NUMERIC(36, 18) NOT NULL DEFAULT 0
);
