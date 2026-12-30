-- Logical links and revocable capabilities; never persist plaintext extraction codes.
CREATE TABLE pan_file_access (
 file_id CHAR(32) CHARACTER SET ascii PRIMARY KEY,
 password_hash VARCHAR(100) CHARACTER SET ascii NULL,
 access_version BIGINT NOT NULL DEFAULT 1,
 price_cents BIGINT NOT NULL DEFAULT 0,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_file_grant (
 token_hash CHAR(64) CHARACTER SET ascii PRIMARY KEY,
 file_id CHAR(32) CHARACTER SET ascii NOT NULL,
 access_version BIGINT NOT NULL,
 purpose VARCHAR(16) CHARACTER SET ascii NOT NULL,
 session_hash CHAR(64) CHARACTER SET ascii NULL,
 expires_at DATETIME NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 INDEX idx_pan_grant_expiry(expires_at),
 INDEX idx_pan_grant_file(file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_file_alias (
 alias VARCHAR(64) CHARACTER SET ascii PRIMARY KEY,
 file_id CHAR(32) CHARACTER SET ascii NOT NULL,
 source VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'legacy',
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 INDEX idx_pan_alias_file(file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
