-- KeepSafe initial schema.
-- Forward-only migration. Never edit after it has been applied to a shared environment.
-- Date-only business values (purchase date, warranty dates, reminder dates) are DATE.
-- Audit timestamps are TIMESTAMPTZ and stored in UTC.

CREATE TABLE users (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email             TEXT NOT NULL UNIQUE CHECK (email = lower(email) AND char_length(email) <= 254),
    password_hash     TEXT NOT NULL,
    email_verified_at TIMESTAMPTZ,
    timezone          TEXT NOT NULL DEFAULT 'Asia/Jakarta' CHECK (char_length(timezone) BETWEEN 1 AND 64),
    last_login_at     TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at        TIMESTAMPTZ
);

CREATE TABLE sessions (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id      UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash   BYTEA NOT NULL UNIQUE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at   TIMESTAMPTZ NOT NULL,
    revoked_at   TIMESTAMPTZ,
    ip_summary   TEXT
);
CREATE INDEX sessions_user_active_idx ON sessions (user_id, revoked_at, expires_at);

CREATE TABLE auth_tokens (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id    UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    purpose    TEXT NOT NULL CHECK (purpose IN ('email_verify', 'password_reset')),
    token_hash BYTEA NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at    TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX auth_tokens_user_purpose_idx ON auth_tokens (user_id, purpose, used_at);

CREATE TABLE items (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_user_id UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    name          VARCHAR(120) NOT NULL CHECK (char_length(trim(name)) BETWEEN 1 AND 120),
    description   TEXT CHECK (description IS NULL OR char_length(description) <= 2000),
    purchased_on  DATE,
    price         NUMERIC(15, 2) CHECK (price IS NULL OR price >= 0),
    currency      CHAR(3) NOT NULL DEFAULT 'IDR' CHECK (currency ~ '^[A-Z]{3}$'),
    merchant      VARCHAR(160) CHECK (merchant IS NULL OR char_length(merchant) <= 160),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at    TIMESTAMPTZ,
    UNIQUE (id, owner_user_id)
);
CREATE INDEX items_owner_active_idx ON items (owner_user_id, deleted_at, created_at DESC, id DESC);

CREATE TABLE file_objects (
    id                          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_user_id               UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    object_key                  TEXT NOT NULL UNIQUE,
    quarantine_key              TEXT NOT NULL UNIQUE,
    original_filename_sanitized VARCHAR(200),
    content_type_verified       TEXT CHECK (content_type_verified IS NULL OR content_type_verified IN ('application/pdf', 'image/jpeg', 'image/png')),
    sha256                      BYTEA CHECK (sha256 IS NULL OR octet_length(sha256) = 32),
    size_bytes                  BIGINT CHECK (size_bytes IS NULL OR (size_bytes > 0 AND size_bytes <= 15728640)),
    status                      TEXT NOT NULL CHECK (status IN ('pending_upload', 'quarantined', 'scanning', 'available', 'rejected', 'failed', 'deleting', 'deleted')),
    scan_result                 TEXT CHECK (scan_result IS NULL OR scan_result IN ('clean', 'malware_detected', 'content_invalid', 'content_type_unsupported', 'scan_unavailable', 'quarantine_missing', 'object_missing')),
    scan_at                     TIMESTAMPTZ,
    created_at                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at                  TIMESTAMPTZ,
    UNIQUE (id, owner_user_id)
);
CREATE INDEX file_objects_owner_status_idx ON file_objects (owner_user_id, status, deleted_at);
CREATE INDEX file_objects_scanning_idx ON file_objects (status, updated_at) WHERE status = 'scanning';

CREATE TABLE documents (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_user_id UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    title         VARCHAR(160) NOT NULL CHECK (char_length(trim(title)) BETWEEN 1 AND 160),
    category      TEXT NOT NULL CHECK (category IN ('receipt', 'warranty_card', 'manual', 'other_safe')),
    notes         TEXT CHECK (notes IS NULL OR char_length(notes) <= 2000),
    item_id       UUID,
    file_id       UUID NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at    TIMESTAMPTZ,
    UNIQUE (id, owner_user_id),
    CONSTRAINT documents_item_same_owner_fk
        FOREIGN KEY (item_id, owner_user_id) REFERENCES items (id, owner_user_id) ON DELETE RESTRICT,
    CONSTRAINT documents_file_same_owner_fk
        FOREIGN KEY (file_id, owner_user_id) REFERENCES file_objects (id, owner_user_id) ON DELETE RESTRICT
);
CREATE INDEX documents_owner_active_idx ON documents (owner_user_id, deleted_at, created_at DESC, id DESC);
CREATE INDEX documents_item_idx ON documents (item_id) WHERE item_id IS NOT NULL;

CREATE TABLE warranties (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_user_id UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    item_id       UUID NOT NULL,
    provider      VARCHAR(160) CHECK (provider IS NULL OR char_length(provider) <= 160),
    start_date    DATE,
    end_date      DATE,
    terms         TEXT CHECK (terms IS NULL OR char_length(terms) <= 4000),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at    TIMESTAMPTZ,
    UNIQUE (id, owner_user_id),
    CONSTRAINT warranties_item_same_owner_fk
        FOREIGN KEY (item_id, owner_user_id) REFERENCES items (id, owner_user_id) ON DELETE RESTRICT,
    CONSTRAINT warranties_date_order_chk
        CHECK (start_date IS NULL OR end_date IS NULL OR end_date >= start_date)
);
CREATE INDEX warranties_owner_end_idx ON warranties (owner_user_id, end_date) WHERE deleted_at IS NULL;
CREATE INDEX warranties_item_idx ON warranties (item_id) WHERE deleted_at IS NULL;

CREATE TABLE warranty_documents (
    warranty_id   UUID NOT NULL,
    document_id   UUID NOT NULL,
    owner_user_id UUID NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (warranty_id, document_id),
    CONSTRAINT wd_warranty_same_owner_fk
        FOREIGN KEY (warranty_id, owner_user_id) REFERENCES warranties (id, owner_user_id) ON DELETE CASCADE,
    CONSTRAINT wd_document_same_owner_fk
        FOREIGN KEY (document_id, owner_user_id) REFERENCES documents (id, owner_user_id) ON DELETE CASCADE
);
CREATE INDEX warranty_documents_document_idx ON warranty_documents (document_id);

CREATE TABLE reminders (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_user_id UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    warranty_id   UUID NOT NULL,
    offset_days   INTEGER NOT NULL CHECK (offset_days BETWEEN 0 AND 365),
    scheduled_for DATE NOT NULL,
    status        TEXT NOT NULL DEFAULT 'scheduled' CHECK (status IN ('scheduled', 'delivered', 'read', 'cancelled', 'failed')),
    delivered_at  TIMESTAMPTZ,
    read_at       TIMESTAMPTZ,
    cancelled_at  TIMESTAMPTZ,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (warranty_id, offset_days, scheduled_for),
    CONSTRAINT reminders_warranty_same_owner_fk
        FOREIGN KEY (warranty_id, owner_user_id) REFERENCES warranties (id, owner_user_id) ON DELETE CASCADE
);
CREATE INDEX reminders_due_idx ON reminders (status, scheduled_for);
CREATE INDEX reminders_owner_idx ON reminders (owner_user_id, status, scheduled_for DESC);

CREATE TABLE idempotency_keys (
    user_id         UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    endpoint        TEXT NOT NULL,
    key             TEXT NOT NULL CHECK (char_length(key) BETWEEN 8 AND 128),
    request_hash    BYTEA NOT NULL,
    resource_id     UUID,
    response_status INTEGER,
    response_body   JSONB,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at      TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (user_id, endpoint, key)
);
CREATE INDEX idempotency_expiry_idx ON idempotency_keys (expires_at);

CREATE TABLE outbox_events (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    aggregate_type TEXT NOT NULL,
    aggregate_id   UUID NOT NULL,
    event_type     TEXT NOT NULL,
    payload        JSONB NOT NULL DEFAULT '{}'::jsonb,
    available_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    attempts       INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    max_attempts   INTEGER NOT NULL DEFAULT 5 CHECK (max_attempts > 0),
    locked_until   TIMESTAMPTZ,
    processed_at   TIMESTAMPTZ,
    dead_at        TIMESTAMPTZ,
    last_error     TEXT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX outbox_pending_idx ON outbox_events (available_at) WHERE processed_at IS NULL AND dead_at IS NULL;
CREATE INDEX outbox_aggregate_idx ON outbox_events (aggregate_type, aggregate_id, created_at DESC);

CREATE TABLE export_requests (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id      UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    status       TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'processing', 'ready', 'failed', 'expired')),
    object_key   TEXT UNIQUE,
    size_bytes   BIGINT CHECK (size_bytes IS NULL OR size_bytes > 0),
    expires_at   TIMESTAMPTZ,
    error_code   TEXT,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at TIMESTAMPTZ
);
CREATE INDEX export_requests_user_idx ON export_requests (user_id, created_at DESC);

CREATE TABLE deletion_requests (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id               UUID NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    scope                 TEXT NOT NULL CHECK (scope IN ('account_delete')),
    status                TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'processing', 'completed', 'failed')),
    requested_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at          TIMESTAMPTZ,
    failure_reason_code   TEXT
);
CREATE INDEX deletion_requests_user_idx ON deletion_requests (user_id, requested_at DESC);
CREATE INDEX deletion_requests_open_idx ON deletion_requests (status) WHERE status IN ('queued', 'processing');

CREATE TABLE audit_events (
    id            BIGSERIAL PRIMARY KEY,
    actor_user_id UUID,
    event_type    TEXT NOT NULL,
    resource_type TEXT,
    resource_id   UUID,
    request_id    TEXT,
    outcome       TEXT NOT NULL CHECK (outcome IN ('success', 'denied', 'failure')),
    occurred_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX audit_events_actor_idx ON audit_events (actor_user_id, occurred_at DESC);
CREATE INDEX audit_events_type_idx ON audit_events (event_type, occurred_at DESC);
