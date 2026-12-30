-- Resume bounded archive content analysis without repeating successful media reviews.
-- Immutable object/member digests plus the effective policy/config digest prevent stale reuse.
CREATE TABLE IF NOT EXISTS pan_archive_member_reviews (
 file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 object_digest CHAR(64) CHARACTER SET ascii NOT NULL,
 member_id CHAR(64) CHARACTER SET ascii NOT NULL,
 policy_digest CHAR(64) CHARACTER SET ascii NOT NULL,
 status VARCHAR(24) CHARACTER SET ascii NOT NULL,
 decision_json MEDIUMTEXT NOT NULL,
 checked_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
 PRIMARY KEY(file_id,object_digest,member_id,policy_digest),
 KEY idx_pan_archive_review_age(checked_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
