-- Add migration script here
CREATE SCHEMA IF NOT EXISTS application;
CREATE TABLE application.users (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email TEXT NOT NULL,
    fullname TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    password_hash TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT true,
    email_verified_at TIMESTAMPTZ
);

-- Unik hanya untuk akun yang belum dihapus: email akun terhapus bisa didaftarkan lagi.
CREATE UNIQUE INDEX users_email_lower_key ON application.users(lower(email)) WHERE deleted_at IS NULL;
