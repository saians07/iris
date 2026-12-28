-- Hitungan percobaan login dan pengiriman email. `key` berisi hash, bukan email/IP mentah.
CREATE TABLE application.auth_rate_limits (
    key            TEXT        PRIMARY KEY,
    hits           BIGINT      NOT NULL,
    window_ends_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX auth_rate_limits_window_ends_at_idx ON application.auth_rate_limits(window_ends_at);
