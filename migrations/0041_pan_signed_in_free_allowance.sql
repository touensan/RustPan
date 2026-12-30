-- Every known signed-in free group receives the same 10 GiB personal usage
-- allowance inside free_local. Anonymous group 2 remains quota-less because
-- each upload is an unowned, individually credentialed file.
UPDATE pan_file_groups
SET max_storage_bytes=10737418240,storage_pool='free_local',overage_cents_per_gib=0
WHERE group_id IN (1,100001,100002);
