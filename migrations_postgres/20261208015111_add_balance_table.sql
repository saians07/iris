-- Add migration script here
CREATE TABLE application.balances (
    currency_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE,
    exchange_id BIGINT REFERENCES application.exchanges(id) ON DELETE CASCADE,
    total NUMERIC(36, 18) NOT NULL DEFAULT 0,
    available NUMERIC(36, 18) NOT NULL DEFAULT 0,
    frozen NUMERIC(36, 18) NOT NULL DEFAULT 0,
    reserved NUMERIC(36, 18) NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    PRIMARY KEY (exchange_id, currency_id)
);
