-- A9: independent credentials, bounded offline queue and finite traffic history.
CREATE TABLE pan_api_key (
 user_id BIGINT PRIMARY KEY,
 key_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 key_prefix VARCHAR(16) CHARACTER SET ascii NOT NULL,
 scopes VARCHAR(120) CHARACTER SET ascii NOT NULL,
 password_stamp CHAR(64) CHARACTER SET ascii NOT NULL,
 legacy_key TINYINT NOT NULL DEFAULT 0,
 expires_at DATETIME NOT NULL,
 revoked_at DATETIME NULL,
 last_used_at DATETIME NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_api_key_hash(key_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_offline_task (
 task_id CHAR(32) CHARACTER SET ascii PRIMARY KEY,
 user_id BIGINT NOT NULL,
 request_key VARCHAR(64) CHARACTER SET ascii NOT NULL,
 request_hash CHAR(64) CHARACTER SET ascii NOT NULL,
 url_cipher TEXT NOT NULL,
 source_host VARCHAR(255) CHARACTER SET ascii NOT NULL,
 file_name VARCHAR(180) NOT NULL,
 max_overage_cents BIGINT NOT NULL DEFAULT 0,
 status VARCHAR(20) CHARACTER SET ascii NOT NULL DEFAULT 'queued',
 expected_bytes BIGINT NOT NULL DEFAULT 0,
 received_bytes BIGINT NOT NULL DEFAULT 0,
 upload_id CHAR(32) CHARACTER SET ascii NULL,
 file_id CHAR(32) CHARACTER SET ascii NULL,
 attempts INT NOT NULL DEFAULT 0,
 available_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 lease_token CHAR(32) CHARACTER SET ascii NULL,
 lease_until DATETIME NULL,
 last_error VARCHAR(250) NOT NULL DEFAULT '',
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_offline_request(user_id,request_key),
 KEY idx_pan_offline_claim(status,available_at,lease_until),
 KEY idx_pan_offline_owner(user_id,created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_offline_lock(lock_id INT PRIMARY KEY) ENGINE=InnoDB;
INSERT INTO pan_offline_lock VALUES(1);

CREATE TABLE pan_access_event (
 event_id BIGINT AUTO_INCREMENT PRIMARY KEY,
 owner_id BIGINT NOT NULL DEFAULT 0,
 file_id VARCHAR(32) CHARACTER SET ascii NOT NULL DEFAULT '',
 kind VARCHAR(16) CHARACTER SET ascii NOT NULL,
 method VARCHAR(8) CHARACTER SET ascii NOT NULL,
 path VARCHAR(220) NOT NULL,
 client_ip VARCHAR(48) CHARACTER SET ascii NOT NULL,
 source_origin VARCHAR(255) CHARACTER SET ascii NOT NULL DEFAULT '',
 response_status INT NOT NULL,
 emitted_bytes BIGINT NOT NULL,
 complete TINYINT NOT NULL,
 elapsed_ms BIGINT NOT NULL,
 created_at DATETIME NOT NULL,
 KEY idx_pan_access_created(created_at,event_id),
 KEY idx_pan_access_owner(owner_id,created_at),
 KEY idx_pan_access_file(file_id,created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_access_daily (
 day DATE NOT NULL,
 owner_id BIGINT NOT NULL,
 file_id VARCHAR(32) CHARACTER SET ascii NOT NULL,
 requests BIGINT NOT NULL DEFAULT 0,
 full_downloads BIGINT NOT NULL DEFAULT 0,
 range_requests BIGINT NOT NULL DEFAULT 0,
 previews BIGINT NOT NULL DEFAULT 0,
 head_requests BIGINT NOT NULL DEFAULT 0,
 failed_streams BIGINT NOT NULL DEFAULT 0,
 emitted_bytes BIGINT NOT NULL DEFAULT 0,
 PRIMARY KEY(day,owner_id,file_id),
 KEY idx_pan_daily_owner(owner_id,day)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

INSERT IGNORE INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
 (3020,'离线下载',3000,7,'offline','pan/offline/index','C','pan:offline:list','download',1),
 (3021,'创建离线任务',3020,1,'','','F','pan:offline:create','#',1),
 (3022,'管理离线任务',3020,2,'','','F','pan:offline:edit','#',1),
 (3023,'开放接口',3000,8,'api','pan/api/index','C','pan:api:manage','link',1),
 (3024,'我的统计',3000,9,'statistics','pan/statistics/index','C','pan:stats:view','chart',1),
 (3120,'流量与任务',3100,10,'traffic','manage/traffic','C','pan:manage:stats:view','chart',1);
INSERT IGNORE INTO sys_role_menu(role_id,menu_id)
 SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 3020 AND 3024 WHERE r.role_key IN('common','admin');
INSERT IGNORE INTO sys_role_menu(role_id,menu_id)
 SELECT r.role_id,3120 FROM sys_role r WHERE r.role_key='admin';
