-- Add migration script here
CREATE TABLE application.pairs (
    base_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE,
    quote_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    PRIMARY kEY (base_id, quote_id)
)
