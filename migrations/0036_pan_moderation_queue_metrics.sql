-- Persist moderation attempt timing so queue positions and ETA estimates are
-- derived from the durable queue rather than browser-local counters.
ALTER TABLE pan_moderation_jobs
  ADD COLUMN started_at DATETIME NULL AFTER last_error,
  ADD COLUMN completed_at DATETIME NULL AFTER started_at,
  ADD KEY idx_pan_moderation_recent_duration(status,completed_at,job_id);

-- Every file needs a job row so review and worker transactions can always lock
-- moderation_jobs before pan_files. Existing terminal files are marked complete;
-- unfinished files are placed back into the durable queue.
INSERT IGNORE INTO pan_moderation_jobs(file_id,status,next_attempt_at)
SELECT file_id,
       CASE WHEN security_status IN ('pending','processing') THEN 'queued' ELSE 'completed' END,
       NOW()
FROM pan_files;
