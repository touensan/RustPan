-- User-authorized maximum; existing and legacy upload sessions never silently spend.
ALTER TABLE pan_upload_sessions ADD COLUMN max_overage_cents BIGINT NOT NULL DEFAULT 0;
