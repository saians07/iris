-- Faktor MFA (TOTP, passkey, kode pemulihan). `data` dikelola Argus: secret TOTP terenkripsi,
-- kode pemulihan berupa hash. `id` passkey diturunkan dari credential-nya, jadi unik antar user.
CREATE TABLE application.user_mfa_factors (
    id         TEXT        PRIMARY KEY,
    user_id    BIGINT      NOT NULL REFERENCES application.users(id),
    kind       TEXT        NOT NULL,
    name       TEXT        NOT NULL,
    data       TEXT        NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX user_mfa_factors_user_id_idx ON application.user_mfa_factors(user_id);
