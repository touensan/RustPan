-- Replay after seed for fresh databases, as roles are created after migrations.
INSERT IGNORE INTO sys_menu (menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
 (3007,'账户设置',3000,3,'account','pan/account/index','C','','user',1),
 (3110,'账户与邮件配置',3100,5,'accounts','manage/accounts','C','pan:account:config:view','email',1);

INSERT IGNORE INTO sys_role_menu (role_id,menu_id)
SELECT role_id,3007 FROM sys_role WHERE role_key='common';

INSERT IGNORE INTO sys_role_menu (role_id,menu_id)
SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id IN (3110,5301,5302,5303,5304)
WHERE r.role_key='admin';
