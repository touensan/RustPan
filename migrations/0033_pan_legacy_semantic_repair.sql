-- B8: reversible, decision-guarded repairs for recoverable BYPAN metadata.
-- No plaintext extraction code is retained in either table.
CREATE TABLE pan_legacy_repair_batch (
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci PRIMARY KEY,
 source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 status VARCHAR(20) CHARACTER SET ascii NOT NULL DEFAULT 'running',
 inserted_files BIGINT NOT NULL DEFAULT 0,
 repaired_passwords BIGINT NOT NULL DEFAULT 0,
 skipped_rows BIGINT NOT NULL DEFAULT 0,
 error_text VARCHAR(120) NOT NULL DEFAULT '',
 started_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 completed_at DATETIME NULL,
 rolled_back_at DATETIME NULL,
 UNIQUE KEY uq_pan_legacy_repair_source(source,source_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_repair_change (
 change_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 action VARCHAR(24) CHARACTER SET ascii NOT NULL,
 legacy_id VARCHAR(191) NOT NULL,
 file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 object_id BIGINT NOT NULL,
 object_created TINYINT NOT NULL DEFAULT 0,
 principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 byte_size BIGINT NOT NULL,
 source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 before_password_hash VARCHAR(100) CHARACTER SET ascii NULL,
 before_access_version BIGINT NULL,
 before_visibility VARCHAR(16) CHARACTER SET ascii NULL,
 before_security_status VARCHAR(24) CHARACTER SET ascii NULL,
 after_password_hash VARCHAR(100) CHARACTER SET ascii NULL,
 after_access_version BIGINT NOT NULL,
 after_visibility VARCHAR(16) CHARACTER SET ascii NOT NULL,
 after_security_status VARCHAR(24) CHARACTER SET ascii NOT NULL,
 repair_scan_id BIGINT NOT NULL,
 applied_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_legacy_repair_change(batch_id,action,file_id),
 KEY idx_pan_legacy_repair_file(file_id,change_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
