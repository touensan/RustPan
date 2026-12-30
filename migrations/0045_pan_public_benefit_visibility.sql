-- Public-benefit storage is funded as a shared free service. Its active files
-- are discoverable after security approval; paid storage retains visibility
-- choices. Security status is deliberately untouched.
INSERT INTO pan_file_events(actor_user_id,principal,file_id,action,detail)
SELECT NULL,f.principal,f.file_id,'policy.visibility.public','公益免费存储文件按站点政策改为公开展示'
FROM pan_files f
JOIN pan_objects o ON o.object_id=f.object_id
WHERE f.deleted_at IS NULL AND o.storage_pool='free_local' AND f.visibility<>'public';

UPDATE pan_files f
JOIN pan_objects o ON o.object_id=f.object_id
SET f.visibility='public',f.updated_at=NOW()
WHERE f.deleted_at IS NULL AND o.storage_pool='free_local' AND f.visibility<>'public';
