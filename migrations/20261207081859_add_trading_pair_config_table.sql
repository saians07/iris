-- Add migration script here
CREATE TABLE application.trading_pair_configs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    exchange_id BIGINT REFERENCES application.exchanges(id) ON DELETE CASCADE,
    pair_id BIGINT REFERENCES application.pairs(id) ON DELETE CASCADE,
    max_amount NUMERIC(19,4) NOT NULL DEFAULT 0,
    max_drawdown FLOAT64 NOT NULL DEFAULT 0.12
);

CREATE INDEX trading_config_exchange ON application.trading_pair_configs (exchange_id);
