-- MySQL 5.7 reports *_bin text as BINARY/VARBINARY to SQLx.
-- Canonical hex IDs/digests and internal codes use ASCII text comparison.
-- OAuth provider subjects remain case-sensitive utf8mb4_bin and decode as UTF-8 bytes.
ALTER TABLE pan_user_storage MODIFY COLUMN principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_objects MODIFY COLUMN sha256 CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_objects MODIFY COLUMN md5 CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_files MODIFY COLUMN file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_files MODIFY COLUMN principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_files MODIFY COLUMN source_upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_files MODIFY COLUMN delete_token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_upload_sessions MODIFY COLUMN upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_upload_sessions MODIFY COLUMN principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_upload_sessions MODIFY COLUMN token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_upload_sessions MODIFY COLUMN expected_sha256 CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_upload_sessions MODIFY COLUMN expected_md5 CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_upload_sessions MODIFY COLUMN completed_file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_upload_sessions MODIFY COLUMN lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_upload_parts MODIFY COLUMN upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_upload_parts MODIFY COLUMN sha256 CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_file_events MODIFY COLUMN principal VARCHAR(80) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_file_events MODIFY COLUMN file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_file_events MODIFY COLUMN upload_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_email_challenge MODIFY COLUMN challenge_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_email_challenge MODIFY COLUMN code_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_oauth_state MODIFY COLUMN state_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_oauth_state MODIFY COLUMN exchange_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_moderation_worker MODIFY COLUMN lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_moderation_jobs MODIFY COLUMN file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_moderation_jobs MODIFY COLUMN lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
ALTER TABLE pan_file_scans MODIFY COLUMN file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_moderation_rules MODIFY COLUMN code VARCHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_file_appeals MODIFY COLUMN file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL;
ALTER TABLE pan_oauth_state MODIFY COLUMN link_token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
