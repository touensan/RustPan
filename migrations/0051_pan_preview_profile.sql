CREATE TABLE IF NOT EXISTS pan_file_preview_profiles (
 file_id VARCHAR(64) NOT NULL PRIMARY KEY,
 object_digest VARCHAR(64) NOT NULL,
 profile_json LONGTEXT NOT NULL,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
UPDATE pan_storage_pool SET name='普通文件（本机）',capacity_bytes=0,cleanup_enabled=0 WHERE pool_key='free_local';
