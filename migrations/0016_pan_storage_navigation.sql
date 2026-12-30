-- Idempotent post-seed replay for the unified administrative area.
INSERT IGNORE INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache)
VALUES(3112,'存储与迁移',3100,7,'storage','manage/storage','C','pan:storage:list','server',1);
INSERT IGNORE INTO sys_role_menu(role_id,menu_id)
SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id IN (3112,5501,5502,5503) WHERE r.role_key='admin';
