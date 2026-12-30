-- Restore the agreed public-benefit pool to 100 GiB. With a 50% target,
-- the overview exposes equal 50 GiB active and cleanup-candidate regions.
UPDATE pan_storage_pool
SET name='100GB公益共享临时池',
    capacity_bytes=107374182400,
    cleanup_enabled=1,
    target_percent=50,
    cleanup_batch=300,
    idle_days=0
WHERE pool_key='free_local';
