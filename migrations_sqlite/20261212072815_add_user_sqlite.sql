-- Add migration script here
CREATE TABLE users (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    email             TEXT    NOT NULL,
    fullname          TEXT    NOT NULL,
    created_at        TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at        TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at        TEXT,
    password_hash     TEXT    NOT NULL,
    is_active         INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    email_verified_at TEXT
);

-- Unik hanya untuk akun yang belum dihapus: email akun terhapus bisa didaftarkan lagi.
CREATE UNIQUE INDEX users_email_lower_key ON users(lower(email)) WHERE deleted_at IS NULL;
