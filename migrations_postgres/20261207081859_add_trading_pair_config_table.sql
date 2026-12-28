-- Add migration script here
CREATE TABLE application.trading_pair_configs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    exchange_id BIGINT REFERENCES application.exchanges(id) ON DELETE CASCADE NOT NULL,
    pair_id BIGINT REFERENCES application.pairs(id) ON DELETE CASCADE,
    max_amount NUMERIC(36,18) NOT NULL DEFAULT 0,
    max_daily_lost DOUBLE PRECISION NOT NULL DEFAULT 0.02,
    is_halted BOOLEAN NOT NULL DEFAULT false,
    halted_at TIMESTAMPTZ,
    is_flatten BOOLEAN NOT NULL DEFAULT false,
    flatten_at TIMESTAMPTZ,
    precision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ
);

CREATE INDEX trading_config_exchange ON application.trading_pair_configs (exchange_id);
