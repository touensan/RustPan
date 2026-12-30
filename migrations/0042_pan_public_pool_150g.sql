-- The local public-benefit tier is a 150 GiB shared temporary pool. Its 50%
-- target creates equal 75 GiB active and cleanup-candidate regions; the worker
-- starts reclaiming at 90% so the hard ceiling remains emergency headroom.
UPDATE pan_storage_pool
SET name='150GB公益共享临时池',
    capacity_bytes=161061273600,
    cleanup_enabled=1,
    target_percent=50,
    cleanup_batch=300,
    idle_days=0
WHERE pool_key='free_local';
