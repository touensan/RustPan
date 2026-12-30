-- Idempotent menu definitions are also run after fresh initialization seeds roles.
INSERT IGNORE INTO sys_menu (menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
 (3000,'我的网盘',0,0,'pan','Layout','M','','documentation',1),
 (3001,'我的文件',3000,1,'files','pan/files/index','C','pan:file:list','documentation',1),
 (3002,'回收站',3000,2,'recycle','pan/files/index','C','pan:file:list','time',1),
 (3003,'上传文件',3001,3,'','','F','pan:file:upload','#',1),
 (3004,'重命名文件',3001,4,'','','F','pan:file:edit','#',1),
 (3005,'删除恢复文件',3001,5,'','','F','pan:file:delete','#',1),
 (3006,'下载文件',3001,6,'','','F','pan:file:download','#',1),
 (3100,'网盘管理',0,1,'manage','Layout','M','','system',1),
 (3101,'文件管理',3100,1,'files','pan/files/index','C','pan:manage:file:list','list',1),
 (3102,'管理重命名',3101,2,'','','F','pan:manage:file:edit','#',1),
 (3103,'管理删除恢复',3101,3,'','','F','pan:manage:file:delete','#',1),
 (3104,'管理下载',3101,4,'','','F','pan:manage:file:download','#',1);

INSERT IGNORE INTO sys_role_menu (role_id,menu_id)
SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 3000 AND 3006
WHERE r.role_key='common';

INSERT IGNORE INTO sys_role_menu (role_id,menu_id)
SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 3100 AND 3104
WHERE r.role_key='admin';
