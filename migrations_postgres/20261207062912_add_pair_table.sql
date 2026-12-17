-- Add migration script here
CREATE TABLE application.pairs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    base_id BIGINT REFERENCES application.currencies(id) NOT NULL ON DELETE CASCADE,
    quote_id BIGINT REFERENCES application.currencies(id) NOT NULL ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX pair_base_and_quote ON application.pairs (base_id, quote_id)
