-- Reversible ledger for restoring verified legacy share links. Plaintext
-- extraction codes and storage credentials are never written here.
CREATE TABLE pan_legacy_share_recovery_batch (
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
 source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 status VARCHAR(20) CHARACTER SET ascii NOT NULL DEFAULT 'running',
 stats_json MEDIUMTEXT NOT NULL,
 error_text VARCHAR(500) NOT NULL DEFAULT '',
 started_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 completed_at DATETIME NULL,
 rolled_back_at DATETIME NULL,
 UNIQUE KEY uq_pan_share_recovery_source(source,source_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_share_recovery_file (
 change_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 legacy_file_id BIGINT NOT NULL,
 file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 object_id BIGINT NOT NULL,
 file_created TINYINT NOT NULL DEFAULT 0,
 object_created TINYINT NOT NULL DEFAULT 0,
 mapping_source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 mapping_created TINYINT NOT NULL DEFAULT 0,
 scan_id BIGINT NULL,
 before_visibility VARCHAR(16) CHARACTER SET ascii NULL,
 after_visibility VARCHAR(16) CHARACTER SET ascii NOT NULL,
 applied_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_share_recovery_file(batch_id,legacy_file_id),
 KEY idx_pan_share_recovery_file(file_id,change_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_share_recovery_share (
 change_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 legacy_share_id BIGINT NOT NULL,
 share_id BIGINT NOT NULL,
 share_created TINYINT NOT NULL DEFAULT 0,
 mapping_created TINYINT NOT NULL DEFAULT 0,
 before_status VARCHAR(16) CHARACTER SET ascii NULL,
 before_access_version BIGINT NULL,
 before_items_json MEDIUMTEXT NOT NULL,
 after_status VARCHAR(16) CHARACTER SET ascii NOT NULL,
 after_access_version BIGINT NOT NULL,
 after_items_json MEDIUMTEXT NOT NULL,
 partial_restore TINYINT NOT NULL DEFAULT 0,
 applied_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_share_recovery_share(batch_id,legacy_share_id),
 KEY idx_pan_share_recovery_share(share_id,change_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
