-- Faktor MFA (TOTP, passkey, kode pemulihan). `data` dikelola Argus: secret TOTP terenkripsi,
-- kode pemulihan berupa hash. `id` passkey diturunkan dari credential-nya, jadi unik antar user.
CREATE TABLE user_mfa_factors (
    id         TEXT    PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id),
    kind       TEXT    NOT NULL,
    name       TEXT    NOT NULL,
    data       TEXT    NOT NULL,
    created_at TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX user_mfa_factors_user_id_idx ON user_mfa_factors(user_id);
