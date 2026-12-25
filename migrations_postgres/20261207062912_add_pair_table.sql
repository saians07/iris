-- Add migration script here
CREATE TABLE application.pairs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    base_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE NOT NULL,
    quote_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX pair_base_and_quote ON application.pairs (base_id, quote_id);
