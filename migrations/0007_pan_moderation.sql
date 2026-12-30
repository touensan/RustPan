CREATE TABLE pan_moderation_worker (
    worker_id INT PRIMARY KEY,
    lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
    lease_until DATETIME NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_moderation_worker(worker_id) VALUES(1);

CREATE TABLE pan_moderation_jobs (
    job_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    status VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'queued',
    attempts INT NOT NULL DEFAULT 0,
    next_attempt_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
    lease_until DATETIME NULL,
    requested_by BIGINT NULL,
    last_error VARCHAR(500) NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_moderation_file(file_id),
    KEY idx_pan_moderation_queue(status,next_attempt_at,job_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_file_scans (
    scan_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    job_id BIGINT NULL,
    status VARCHAR(24) CHARACTER SET ascii NOT NULL,
    source VARCHAR(40) CHARACTER SET ascii NOT NULL,
    provider VARCHAR(100) NOT NULL DEFAULT '',
    risk_score DOUBLE NOT NULL DEFAULT 0,
    reason VARCHAR(1000) NOT NULL DEFAULT '',
    evidence_json MEDIUMTEXT NOT NULL,
    reviewer_id BIGINT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    KEY idx_pan_scans_file(file_id,scan_id),
    KEY idx_pan_scans_status(status,scan_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_moderation_rules (
    rule_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    code VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    title VARCHAR(100) NOT NULL,
    match_type VARCHAR(16) CHARACTER SET ascii NOT NULL,
    match_value VARCHAR(200) NOT NULL,
    action VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'manual_review',
    enabled TINYINT NOT NULL DEFAULT 1,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_rule_code(code)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_file_appeals (
    appeal_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    user_id BIGINT NOT NULL,
    reason VARCHAR(1000) NOT NULL,
    status VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'pending',
    appeal_day DATE NOT NULL,
    reviewer_id BIGINT NULL,
    review_note VARCHAR(1000) NOT NULL DEFAULT '',
    reviewed_at DATETIME NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_appeal_daily(file_id,user_id,appeal_day),
    KEY idx_pan_appeals_user(user_id,status,appeal_id),
    KEY idx_pan_appeals_review(status,appeal_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
