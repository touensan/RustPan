-- New storage drivers operate only in RustPan-owned roots/prefixes.
CREATE TABLE pan_storage_pool (
 pool_key VARCHAR(32) CHARACTER SET ascii PRIMARY KEY,
 driver VARCHAR(12) CHARACTER SET ascii NOT NULL,
 name VARCHAR(80) NOT NULL,
 enabled TINYINT NOT NULL DEFAULT 1,
 paid_only TINYINT NOT NULL DEFAULT 1,
 read_only TINYINT NOT NULL DEFAULT 0,
 config_ref BIGINT NULL,
 capacity_bytes BIGINT NOT NULL DEFAULT 0,
 cleanup_enabled TINYINT NOT NULL DEFAULT 0,
 target_percent INT NOT NULL DEFAULT 90,
 cleanup_batch INT NOT NULL DEFAULT 300,
 idle_days INT NOT NULL DEFAULT 30,
 fallback_pool VARCHAR(32) CHARACTER SET ascii NULL,
 updated_by BIGINT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_storage_pool(pool_key,driver,name,paid_only) VALUES
 ('free_local','local','免费本地池',0),('paid_local','local','付费本地池',1);
CREATE TABLE pan_storage_assignment (
 user_id BIGINT PRIMARY KEY,
 pool_key VARCHAR(32) CHARACTER SET ascii NOT NULL,
 expires_at DATETIME NOT NULL,
 source VARCHAR(32) CHARACTER SET ascii NOT NULL DEFAULT 'admin_test',
 updated_by BIGINT NULL,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
ALTER TABLE pan_objects
 ADD COLUMN storage_state VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'ready',
 ADD COLUMN read_only TINYINT NOT NULL DEFAULT 0,
 ADD COLUMN lease_token VARCHAR(64) CHARACTER SET ascii NULL,
 ADD COLUMN lease_until DATETIME NULL,
 ADD COLUMN verified_at DATETIME NULL,
 ADD COLUMN object_version BIGINT NOT NULL DEFAULT 1,
 ADD INDEX idx_pan_object_gc(storage_state,ref_count,lease_until);
CREATE TABLE pan_storage_lock (
 lock_name VARCHAR(32) CHARACTER SET ascii PRIMARY KEY,
 lease_token VARCHAR(64) CHARACTER SET ascii NULL,
 lease_until DATETIME NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_storage_lock(lock_name) VALUES ('cleanup'),('cache'),('migration_queue');
CREATE TABLE pan_storage_cache (
 cache_id VARCHAR(32) CHARACTER SET ascii PRIMARY KEY,
 object_id BIGINT NOT NULL,
 byte_size BIGINT NOT NULL,
 cache_path VARCHAR(255) NOT NULL,
 expires_at DATETIME NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 INDEX idx_pan_cache_expiry(expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_storage_migration (
 migration_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 object_id BIGINT NOT NULL,
 target_pool VARCHAR(32) CHARACTER SET ascii NOT NULL,
 target_object_id BIGINT NULL,
 status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'pending',
 attempts INT NOT NULL DEFAULT 0,
 lease_until DATETIME NULL,
 available_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 source_bytes BIGINT NULL,
 verified_sha256 VARCHAR(64) CHARACTER SET ascii NULL,
 moved_references BIGINT NOT NULL DEFAULT 0,
 last_error VARCHAR(160) NOT NULL DEFAULT '',
 created_by BIGINT NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_migration_target(object_id,target_pool),
 INDEX idx_pan_migration_queue(status,available_at,lease_until)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_storage_multipart (
 multipart_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 pool_key VARCHAR(32) CHARACTER SET ascii NOT NULL,
 object_path VARCHAR(512) NOT NULL,
 upload_id VARCHAR(2048) NOT NULL,
 expires_at DATETIME NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 INDEX idx_pan_multipart_expiry(expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_storage_cleanup_log (
 cleanup_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 object_id BIGINT NULL,
 file_id VARCHAR(32) CHARACTER SET ascii NULL,
 pool_key VARCHAR(32) CHARACTER SET ascii NOT NULL,
 action VARCHAR(32) CHARACTER SET ascii NOT NULL,
 byte_size BIGINT NOT NULL DEFAULT 0,
 detail VARCHAR(160) NOT NULL DEFAULT '',
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 INDEX idx_pan_cleanup_time(created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_storage_tombstone (
 file_id VARCHAR(32) CHARACTER SET ascii PRIMARY KEY,
 sha256 VARCHAR(64) CHARACTER SET ascii NOT NULL,
 md5 VARCHAR(32) CHARACTER SET ascii NOT NULL,
 user_id BIGINT NULL,
 name VARCHAR(255) NOT NULL,
 visibility VARCHAR(16) CHARACTER SET ascii NOT NULL,
 byte_size BIGINT NOT NULL,
 reason VARCHAR(32) CHARACTER SET ascii NOT NULL DEFAULT 'free_pool_capacity',
 cleaned_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 INDEX idx_pan_tombstone_sha(sha256),
 INDEX idx_pan_tombstone_md5(md5)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,is_frame,is_cache,menu_type,visible,status,perms,icon,create_by,create_time) VALUES
 (5501,'存储池查看',0,1,'','','1','0','F','0','0','pan:storage:list','#','system',NOW()),
 (5502,'存储池配置',0,2,'','','1','0','F','0','0','pan:storage:edit','#','system',NOW()),
 (5503,'存储迁移',0,3,'','','1','0','F','0','0','pan:storage:migrate','#','system',NOW());
