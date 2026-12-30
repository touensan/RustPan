-- The free/default allowance is one shared temporary pool, not 10 GiB per user.
-- Paid and legacy pools remain outside the automatic free-pool cleanup policy.
UPDATE pan_storage_pool
SET name='10GB共享临时池',capacity_bytes=10737418240,cleanup_enabled=1,target_percent=50,
    cleanup_batch=LEAST(GREATEST(cleanup_batch,1),300),idle_days=0
WHERE pool_key='free_local' AND paid_only=0 AND read_only=0;

UPDATE pan_file_groups
SET max_storage_bytes=10737418240,storage_pool='free_local',overage_cents_per_gib=0
WHERE group_id=100001;
