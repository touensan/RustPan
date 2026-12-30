-- Quark-bound uploads are durable local objects until a content decision exists.
CREATE TABLE pan_review_staging_pool (
  pool_key VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci PRIMARY KEY,
  target_pool VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  UNIQUE KEY uq_review_target(target_pool)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
ALTER TABLE pan_moderation_jobs
  ADD COLUMN phase VARCHAR(24) NOT NULL DEFAULT '',
  ADD COLUMN last_duration_seconds INT NOT NULL DEFAULT 0;
ALTER TABLE pan_moderation_worker ADD COLUMN dispatch_count BIGINT NOT NULL DEFAULT 0;
