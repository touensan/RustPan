-- A15: absence of a content SHA256 is represented honestly. Only new uploads and
-- independently verified migrations use sha256_verified. Importers MUST provide
-- legacy_md5 or historical_sha256 and keep original shared sources read_only=1.
ALTER TABLE pan_objects
 MODIFY COLUMN sha256 VARCHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 ADD COLUMN digest_state VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'sha256_verified',
 ADD COLUMN legacy_digest_source VARCHAR(120) NULL,
 ADD COLUMN legacy_locator_hash VARCHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 ADD UNIQUE KEY uq_pan_legacy_locator(storage_pool,legacy_locator_hash);
-- legacy_locator_hash is SHA256 of the canonical source key for stable source
-- identity; it is explicitly NOT a digest of file content and never used as one.
-- Existing ZIPs retain their actual SHA and optionally gain a matching MD5.
ALTER TABLE pan_zip_items
 MODIFY COLUMN sha256 VARCHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 ADD COLUMN md5 VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
UPDATE pan_zip_items i JOIN pan_files f ON f.file_id=i.file_id
 JOIN pan_objects o ON o.object_id=f.object_id
 SET i.md5=o.md5 WHERE i.sha256=o.sha256 AND i.byte_size=o.byte_size;
ALTER TABLE pan_storage_tombstone
 MODIFY COLUMN sha256 VARCHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL;
