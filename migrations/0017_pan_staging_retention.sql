-- Run while RustPan is stopped. Do not modify an already applied migration.
ALTER TABLE pan_upload_sessions
 ADD COLUMN staging_reserved_bytes BIGINT NOT NULL DEFAULT 0;

-- Old closed sessions might have residual files after a crash. Charge their full
-- reservation until the cleanup worker has verified physical removal.
UPDATE pan_upload_sessions SET staging_reserved_bytes=expected_bytes*2
 WHERE status='open' OR cleaned_at IS NULL;
UPDATE pan_storage_budget SET staging_reserved_bytes=(
 SELECT COALESCE(SUM(staging_reserved_bytes),0) FROM pan_upload_sessions
) WHERE budget_id=1;

CREATE INDEX idx_pan_session_retention ON pan_upload_sessions(status,cleaned_at,updated_at);
