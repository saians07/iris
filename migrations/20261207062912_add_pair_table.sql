-- Add migration script here
CREATE TABLE application.pairs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    base_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE,
    quote_id BIGINT REFERENCES application.currencies(id) ON DELETE CASCADE,
)
