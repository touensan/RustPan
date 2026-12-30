-- B7: immutable imported counters stay separate from RustPan's event-derived metrics.
CREATE TABLE pan_file_metric_baseline (
 file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci PRIMARY KEY,
 source VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 legacy_accesses BIGINT NOT NULL DEFAULT 0,
 legacy_downloads BIGINT NOT NULL DEFAULT 0,
 legacy_previews BIGINT NOT NULL DEFAULT 0,
 captured_at DATETIME NULL,
 import_batch CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 CONSTRAINT fk_pan_metric_baseline_file FOREIGN KEY(file_id) REFERENCES pan_files(file_id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_metric_batch (
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci PRIMARY KEY,
 source VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 source_snapshot_at DATETIME NULL,
 source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 status VARCHAR(16) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 matched_files BIGINT NOT NULL DEFAULT 0,
 inserted_rows BIGINT NOT NULL DEFAULT 0,
 updated_rows BIGINT NOT NULL DEFAULT 0,
 skipped_rows BIGINT NOT NULL DEFAULT 0,
 error_text VARCHAR(120) NOT NULL DEFAULT '',
 started_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 completed_at DATETIME NULL,
 rolled_back_at DATETIME NULL,
 UNIQUE KEY uq_pan_legacy_metric_snapshot(source,source_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_metric_change (
 change_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 action VARCHAR(12) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 before_source VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 before_accesses BIGINT NULL,
 before_downloads BIGINT NULL,
 before_previews BIGINT NULL,
 before_captured_at DATETIME NULL,
 before_import_batch CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 UNIQUE KEY uq_pan_legacy_metric_change(batch_id,file_id),
 KEY idx_pan_legacy_metric_change_file(file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
