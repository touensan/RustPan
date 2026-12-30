-- R2 streaming multipart uploads (no local staging ceiling) and paid-member async moderation.
ALTER TABLE pan_files
 ADD COLUMN async_moderation TINYINT(1) NOT NULL DEFAULT 0 AFTER security_status;

ALTER TABLE pan_upload_sessions
 ADD COLUMN storage_pool VARCHAR(32) CHARACTER SET ascii NOT NULL DEFAULT '' AFTER target_password_hash,
 ADD COLUMN remote_object_path VARCHAR(255) CHARACTER SET ascii DEFAULT NULL AFTER storage_pool,
 ADD COLUMN remote_upload_id VARCHAR(2048) CHARACTER SET ascii DEFAULT NULL AFTER remote_object_path;

ALTER TABLE pan_upload_parts
 ADD COLUMN remote_etag VARCHAR(255) CHARACTER SET ascii DEFAULT NULL AFTER part_path;
