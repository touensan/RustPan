-- Correct the deployed 0039 interpretation: 100 GiB is the shared physical
-- pool (50 GiB active plus 50 GiB cleanup zone); 10 GiB remains per-account
-- logical usage in pan_file_groups.
UPDATE pan_storage_pool
SET name='100GB共享临时池',capacity_bytes=107374182400,cleanup_enabled=1,target_percent=50,
    cleanup_batch=LEAST(GREATEST(cleanup_batch,1),300),idle_days=0
WHERE pool_key='free_local' AND paid_only=0 AND read_only=0;

UPDATE pan_file_groups
SET max_storage_bytes=10737418240,storage_pool='free_local',overage_cents_per_gib=0
WHERE group_id=100001;

-- Anonymous uploads have no cross-upload/account quota. Every anonymous upload
-- has its own revocation credential and is constrained only by the per-file
-- limit plus the physical 100 GiB public pool.
UPDATE pan_file_groups SET max_storage_bytes=0 WHERE group_id=2;

-- A paid order protects the user's existing free files in the same transaction
-- that grants membership. The worker then moves each logical file separately,
-- so a deduplicated object shared with another user is never reassigned wholesale.
CREATE TABLE pan_paid_file_migration (
 migration_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 file_id VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 user_id BIGINT NOT NULL,
 target_pool VARCHAR(32) CHARACTER SET ascii NOT NULL,
 source_object_id BIGINT NOT NULL,
 target_object_id BIGINT NULL,
 status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'pending',
 attempts INT NOT NULL DEFAULT 0,
 lease_until DATETIME NULL,
 available_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 last_error VARCHAR(200) NOT NULL DEFAULT '',
 protected_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 completed_at DATETIME NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_paid_file_migration(file_id),
 INDEX idx_pan_paid_file_queue(status,available_at,lease_until),
 INDEX idx_pan_paid_file_user(user_id,status)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
