-- Hitungan percobaan login dan pengiriman email. `key` berisi hash, bukan email/IP mentah.
CREATE TABLE auth_rate_limits (
    key            TEXT    PRIMARY KEY,
    hits           INTEGER NOT NULL,
    window_ends_at TEXT    NOT NULL
);

CREATE INDEX auth_rate_limits_window_ends_at_idx ON auth_rate_limits(window_ends_at);
