-- Shared fixed-window rate-limit buckets for multi-instance API deployments.
--
-- `bucket_key` is a SHA-256 hex digest of the server-defined scope and the
-- request key (email, IP address, or user id), so raw personal data is never
-- stored here. `window_start` uses the database clock so every API instance
-- agrees on the current window. Rows are pruned opportunistically by the
-- limiter and by the worker retention job once they are older than the longest
-- window (one hour).
CREATE TABLE rate_limit_buckets (
    scope        TEXT NOT NULL,
    bucket_key   TEXT NOT NULL CHECK (char_length(bucket_key) = 64),
    window_start TIMESTAMPTZ NOT NULL,
    count        INTEGER NOT NULL CHECK (count >= 0),
    PRIMARY KEY (scope, bucket_key)
);

CREATE INDEX rate_limit_buckets_window_idx ON rate_limit_buckets (window_start);
