ALTER TABLE pan_storage_migration
 ADD COLUMN campaign_id BIGINT NULL,
 ADD COLUMN source_pool VARCHAR(32) CHARACTER SET ascii NULL AFTER source_bytes,
 ADD COLUMN transfer_bytes BIGINT NOT NULL DEFAULT 0 AFTER source_pool,
 ADD COLUMN transfer_phase VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'pending' AFTER transfer_bytes,
 ADD COLUMN transfer_started_at DATETIME NULL AFTER transfer_phase,
 ADD COLUMN progress_at DATETIME NULL AFTER transfer_started_at;
CREATE TABLE pan_storage_campaign (
 campaign_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 kind VARCHAR(32) CHARACTER SET ascii NOT NULL,
 target_pool VARCHAR(32) CHARACTER SET ascii NOT NULL,
 status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'active',
 created_by BIGINT NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_storage_campaign(kind,target_pool),
 INDEX idx_pan_storage_campaign(status)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_storage_migration_file (
 migration_id BIGINT NOT NULL,
 file_id VARCHAR(32) CHARACTER SET ascii NOT NULL,
 name VARCHAR(512) NOT NULL,
 extension VARCHAR(32) NOT NULL,
 user_id BIGINT NULL,
 byte_size BIGINT NOT NULL,
 PRIMARY KEY(migration_id,file_id),
 INDEX idx_pan_migration_file(file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
