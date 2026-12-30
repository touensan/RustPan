-- Re-run after the upstream role/menu seed, like 0006_pan_navigation.sql.
INSERT IGNORE INTO sys_menu (menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
 (5200,'安全审核',3100,2,'moderation','pan/moderation/index','C','pan:manage:moderation:list','validCode',1),
 (5201,'人工复核',5200,1,'','','F','pan:manage:moderation:review','#',1),
 (5202,'审核规则配置',5200,2,'','','F','pan:manage:moderation:config','#',1),
 (5210,'我的申诉',3000,3,'appeals','pan/appeals/index','C','pan:file:appeal','message',1);

INSERT IGNORE INTO sys_role_menu (role_id,menu_id)
SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 5200 AND 5202 WHERE r.role_key='admin';
INSERT IGNORE INTO sys_role_menu (role_id,menu_id)
SELECT r.role_id,5210 FROM sys_role r WHERE r.role_key IN ('common','admin');
