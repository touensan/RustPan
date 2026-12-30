-- RustPan file identities are separate from physical content hashes and login identities.
CREATE TABLE pan_file_groups (
    group_id BIGINT PRIMARY KEY,
    name VARCHAR(80) NOT NULL,
    enabled TINYINT NOT NULL DEFAULT 1,
    allow_upload TINYINT NOT NULL DEFAULT 1,
    allow_delete TINYINT NOT NULL DEFAULT 1,
    allow_preview TINYINT NOT NULL DEFAULT 1,
    max_file_bytes BIGINT NOT NULL,
    max_storage_bytes BIGINT NOT NULL,
    max_active_uploads INT NOT NULL DEFAULT 8,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_file_groups (group_id,name,max_file_bytes,max_storage_bytes,max_active_uploads) VALUES
    (1,'普通用户',268435456,1073741824,8),
    (2,'匿名上传',33554432,67108864,2);

CREATE TABLE pan_user_storage (
    principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
    user_id BIGINT NULL,
    group_id BIGINT NOT NULL DEFAULT 1,
    used_bytes BIGINT NOT NULL DEFAULT 0,
    reserved_bytes BIGINT NOT NULL DEFAULT 0,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_storage_user (user_id),
    KEY idx_pan_storage_group (group_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_storage_budget (
    budget_id INT PRIMARY KEY,
    staging_reserved_bytes BIGINT NOT NULL DEFAULT 0,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_storage_budget (budget_id) VALUES (1);

CREATE TABLE pan_objects (
    object_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    storage_pool VARCHAR(40) CHARACTER SET ascii NOT NULL DEFAULT 'free_local',
    sha256 CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    md5 CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    byte_size BIGINT NOT NULL,
    object_path VARCHAR(255) CHARACTER SET ascii NOT NULL,
    ref_count BIGINT NOT NULL DEFAULT 0,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_object_content (storage_pool,sha256),
    KEY idx_pan_objects_gc (ref_count,updated_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_files (
    file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
    principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    user_id BIGINT NULL,
    object_id BIGINT NOT NULL,
    source_upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    name VARCHAR(180) NOT NULL,
    extension VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT '',
    byte_size BIGINT NOT NULL,
    visibility VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'private',
    security_status VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'pending',
    delete_token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NULL,
    deleted_at DATETIME NULL,
    deletion_reason VARCHAR(24) CHARACTER SET ascii NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_file_upload (source_upload_id),
    KEY idx_pan_file_owner (principal,deleted_at,created_at,file_id),
    KEY idx_pan_file_user (user_id,deleted_at),
    KEY idx_pan_file_object (object_id),
    KEY idx_pan_file_security (security_status,deleted_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_upload_sessions (
    upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
    principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    user_id BIGINT NULL,
    token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NULL,
    name VARCHAR(180) NOT NULL,
    extension VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT '',
    expected_bytes BIGINT NOT NULL,
    expected_sha256 CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NULL,
    expected_md5 CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
    chunk_bytes BIGINT NOT NULL,
    part_count INT NOT NULL,
    received_bytes BIGINT NOT NULL DEFAULT 0,
    status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'open',
    completed_file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
    lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
    lease_until DATETIME NULL,
    expires_at DATETIME NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    KEY idx_pan_upload_owner (principal,status),
    KEY idx_pan_upload_expiry (status,expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_upload_parts (
    upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    part_index INT NOT NULL,
    byte_size BIGINT NOT NULL,
    sha256 CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    part_path VARCHAR(255) CHARACTER SET ascii NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (upload_id,part_index)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_file_events (
    event_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    actor_user_id BIGINT NULL,
    principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
    upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
    action VARCHAR(40) CHARACTER SET ascii NOT NULL,
    detail VARCHAR(500) NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    KEY idx_pan_events_file (file_id,event_id),
    KEY idx_pan_events_created (created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
