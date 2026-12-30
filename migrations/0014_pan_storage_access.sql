-- Preserve the initialized 0009 checksum; storage cleanup observes actual content access.
ALTER TABLE pan_objects ADD COLUMN last_access_at DATETIME NULL AFTER verified_at;
