-- Retry only while useful work continues; never grant access on exhaustion.
ALTER TABLE pan_moderation_jobs
 ADD COLUMN stalled_attempts INT NOT NULL DEFAULT 0,
 ADD COLUMN progress_count BIGINT NOT NULL DEFAULT 0;

-- Stop existing runaway work. The engine upgrade requeues only affected
-- archives once; other exhausted tasks require an explicit rescan after repair.
UPDATE pan_moderation_jobs j JOIN pan_files f ON f.file_id=j.file_id
 SET j.status='repair_wait',j.stalled_attempts=5,
 j.last_error=CONCAT('retry_limit_reached：连续检测未取得可靠结果，已停止自动重试；',LEFT(j.last_error,400)),
 j.lease_token=NULL,j.lease_until=NULL,j.phase=''
 WHERE j.status='retry_wait' AND j.attempts>=5 AND f.deleted_at IS NULL;
