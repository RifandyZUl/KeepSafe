-- Optional second factor (TOTP, RFC 6238). The secret is pending until
-- `totp_enabled_at` is set; `totp_last_step` refuses a code that was already used.
ALTER TABLE users
    ADD COLUMN totp_secret     BYTEA,
    ADD COLUMN totp_enabled_at TIMESTAMPTZ,
    ADD COLUMN totp_last_step  BIGINT;
