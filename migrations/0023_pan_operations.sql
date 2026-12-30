-- A12: authenticated diagnostics, bounded support sessions and operational audit.
CREATE TABLE pan_support_session (
 token_hash CHAR(64) CHARACTER SET ascii PRIMARY KEY,
 actor_id BIGINT NOT NULL,
 actor_session_hash CHAR(64) CHARACTER SET ascii NOT NULL,
 target_user_id BIGINT NOT NULL,
 reason VARCHAR(500) NOT NULL,
 expires_at DATETIME NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 KEY idx_pan_support_expiry(expires_at), KEY idx_pan_support_actor(actor_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_operations_audit (
 audit_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 actor_id BIGINT NOT NULL,
 action VARCHAR(48) CHARACTER SET ascii NOT NULL,
 target_type VARCHAR(32) CHARACTER SET ascii NOT NULL,
 target_id VARCHAR(80) CHARACTER SET ascii NOT NULL,
 reason VARCHAR(500) NOT NULL,
 details_json TEXT NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 KEY idx_pan_ops_target(target_type,target_id,audit_id), KEY idx_pan_ops_actor(actor_id,audit_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT IGNORE INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
(5800,'运行与诊断',3100,20,'operations','manage/operations','C','pan:manage:operations:view','monitor',1),
(5801,'网盘用户',3100,21,'users','manage/users','C','pan:manage:user:list','user',1),
(5802,'运营审计',3100,22,'audit','manage/audit','C','pan:manage:audit:list','log',1),
(5803,'用户维护',5801,1,'#',NULL,'F','pan:manage:user:edit','#',1),
(5804,'撤销开放凭据',5801,2,'#',NULL,'F','pan:manage:user:revoke-api','#',1),
(5805,'只读模拟登录',5801,3,'#',NULL,'F','pan:manage:user:impersonate','#',1),
(5806,'运营报表导出',5802,1,'#',NULL,'F','pan:manage:export','#',1);
INSERT IGNORE INTO sys_role_menu(role_id,menu_id) SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 5800 AND 5806 WHERE r.role_key='admin';
