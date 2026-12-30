-- Public-storage lifecycle visibility, upload origin auditing and persistent translations.
ALTER TABLE pan_upload_sessions
  ADD COLUMN upload_ip VARCHAR(48) CHARACTER SET ascii NULL AFTER token_hash,
  ADD COLUMN upload_ip_location VARCHAR(160) NOT NULL DEFAULT '' AFTER upload_ip;

ALTER TABLE pan_files
  ADD COLUMN upload_ip VARCHAR(48) CHARACTER SET ascii NULL AFTER source_upload_id,
  ADD COLUMN upload_ip_location VARCHAR(160) NOT NULL DEFAULT '' AFTER upload_ip,
  ADD KEY idx_pan_file_upload_ip (upload_ip);

CREATE TABLE pan_ip_location_cache (
  ip_address VARCHAR(48) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
  location VARCHAR(160) NOT NULL DEFAULT '',
  provider VARCHAR(32) CHARACTER SET ascii NOT NULL DEFAULT '',
  status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'pending',
  attempts INT NOT NULL DEFAULT 0,
  expires_at DATETIME NULL,
  updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  KEY idx_pan_ip_location_expiry (status,expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_translation_cache (
  language VARCHAR(12) CHARACTER SET ascii NOT NULL,
  source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  context_name VARCHAR(48) CHARACTER SET ascii NOT NULL DEFAULT '',
  source_text TEXT NOT NULL,
  translated_text TEXT NOT NULL,
  provider VARCHAR(100) NOT NULL DEFAULT '',
  updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY(language,source_hash),
  KEY idx_pan_translation_updated(updated_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

-- The公益池 is a fixed 100 GiB shared pool. The hottest 50 GiB is retained;
-- when a new write would exceed 100 GiB, the colder half is reclaimed.
UPDATE pan_storage_pool
SET capacity_bytes=107374182400,
    cleanup_enabled=1,
    target_percent=50,
    cleanup_batch=300,
    idle_days=0
WHERE pool_key='free_local';
