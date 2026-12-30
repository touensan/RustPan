-- A15: immutable source mappings and resumable import evidence.  These tables
-- never drive payment replay and contain no legacy secrets or session tokens.
CREATE TABLE pan_legacy_import_batch (
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
 source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 snapshot_at DATETIME NOT NULL,
 source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 status VARCHAR(20) CHARACTER SET ascii NOT NULL DEFAULT 'running',
 stats_json MEDIUMTEXT NOT NULL,
 error_text VARCHAR(500) NOT NULL DEFAULT '',
 started_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 completed_at DATETIME NULL,
 UNIQUE KEY uq_pan_legacy_snapshot(source,source_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_entity_map (
 source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 entity VARCHAR(40) CHARACTER SET ascii NOT NULL,
 legacy_id VARCHAR(191) NOT NULL,
 new_id VARCHAR(191) NOT NULL,
 source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 imported_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 PRIMARY KEY(source,entity,legacy_id),
 UNIQUE KEY uq_pan_legacy_new(source,entity,new_id),
 KEY idx_pan_legacy_batch(batch_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_login_alias (
 alias VARCHAR(64) COLLATE utf8mb4_unicode_ci PRIMARY KEY,
 user_id BIGINT NOT NULL,
 source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_legacy_alias_source(source,user_id,alias),
 KEY idx_pan_legacy_alias_user(user_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_financial_fact (
 source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 entity VARCHAR(40) CHARACTER SET ascii NOT NULL,
 legacy_id VARCHAR(191) NOT NULL,
 user_id BIGINT NULL,
 fact_json MEDIUMTEXT NOT NULL,
 source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 imported_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 PRIMARY KEY(source,entity,legacy_id),
 KEY idx_pan_legacy_fact_user(user_id,entity),
 KEY idx_pan_legacy_fact_batch(batch_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_import_difference (
 difference_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 source VARCHAR(80) CHARACTER SET ascii NOT NULL,
 entity VARCHAR(40) CHARACTER SET ascii NOT NULL,
 legacy_id VARCHAR(191) NOT NULL,
 kind VARCHAR(40) CHARACTER SET ascii NOT NULL,
 detail VARCHAR(500) NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_legacy_difference(batch_id,entity,legacy_id,kind),
 KEY idx_pan_legacy_difference_batch(batch_id,difference_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
