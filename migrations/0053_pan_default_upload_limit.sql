-- Restore the intended 1 GiB per-file limit for the two default groups.
-- Keep all other group, storage and membership settings intact.
UPDATE pan_file_groups
SET max_file_bytes = 1073741824
WHERE group_id IN (1, 2);
