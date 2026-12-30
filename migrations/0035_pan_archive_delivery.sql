-- Free/guest uploads land locally first. A separately configured archive pool can
-- receive proven-demand public objects and serve their bytes from its own domain.
ALTER TABLE pan_storage_pool
 ADD COLUMN public_base_url VARCHAR(255) CHARACTER SET ascii NULL AFTER fallback_pool,
 ADD COLUMN archive_downloads BIGINT NOT NULL DEFAULT 0 AFTER public_base_url,
 ADD INDEX idx_pan_pool_archive(enabled,archive_downloads);
