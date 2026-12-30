-- Shares reference logical files; ZIP objects are private and retain reservations until removal.
CREATE TABLE pan_shares (
 share_id BIGINT PRIMARY KEY AUTO_INCREMENT,
 code VARCHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL UNIQUE,
 user_id BIGINT NOT NULL,title VARCHAR(120) NOT NULL,description VARCHAR(500) NOT NULL DEFAULT '',
 password_hash VARCHAR(100) CHARACTER SET ascii NULL,expires_at DATETIME NULL,
 status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'active',access_version BIGINT NOT NULL DEFAULT 1,
 price_cents BIGINT NOT NULL DEFAULT 0,view_count BIGINT NOT NULL DEFAULT 0,download_count BIGINT NOT NULL DEFAULT 0,deleted_at DATETIME NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 INDEX idx_pan_share_owner(user_id,deleted_at,share_id),INDEX idx_pan_share_expiry(expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_share_items (
 share_id BIGINT NOT NULL,file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,position INT NOT NULL,
 PRIMARY KEY(share_id,file_id),INDEX idx_pan_share_item_file(file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_share_grants (
 token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci PRIMARY KEY,share_id BIGINT NOT NULL,
 access_version BIGINT NOT NULL,expires_at DATETIME NOT NULL,INDEX idx_pan_share_grant_expiry(expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_zip_jobs (
 job_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci PRIMARY KEY,
 user_id BIGINT NULL,share_id BIGINT NULL,share_version BIGINT NULL,
 status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'queued',source_bytes BIGINT NOT NULL,file_count INT NOT NULL,
 zip_bytes BIGINT NOT NULL DEFAULT 0,zip_sha256 CHAR(64) CHARACTER SET ascii NULL,
 reserved_bytes BIGINT NOT NULL,progress INT NOT NULL DEFAULT 0,error VARCHAR(500) NOT NULL DEFAULT '',
 token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 session_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL,
 key_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NULL,auth_cipher TEXT NOT NULL,
 lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL,lease_until DATETIME NULL,
 expires_at DATETIME NOT NULL,cleaned_at DATETIME NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 INDEX idx_pan_zip_owner(user_id,created_at),INDEX idx_pan_zip_queue(status,created_at),INDEX idx_pan_zip_expiry(expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_zip_items (
 job_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 position INT NOT NULL,name VARCHAR(180) NOT NULL,byte_size BIGINT NOT NULL,sha256 CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
 PRIMARY KEY(job_id,file_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_zip_budget (
 budget_id INT PRIMARY KEY,reserved_bytes BIGINT NOT NULL DEFAULT 0,
 lease_token CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL,lease_until DATETIME NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_zip_budget(budget_id) VALUES(1);
CREATE TABLE pan_zip_readers (
 token CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci PRIMARY KEY,
 job_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,expires_at DATETIME NOT NULL,
 INDEX idx_pan_zip_reader_job(job_id,expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT IGNORE INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
 (5600,'我的分享',3000,6,'shares','pan/shares/index','C','pan:share:list','share',1),
 (5601,'创建分享',5600,1,'','','F','pan:share:create','#',1),
 (5602,'编辑分享',5600,2,'','','F','pan:share:edit','#',1),
 (5603,'删除分享',5600,3,'','','F','pan:share:delete','#',1),
 (5610,'分享管理',3100,5,'shares','pan/shares/index','C','pan:manage:share:list','share',1),
 (5611,'管理分享编辑',5610,1,'','','F','pan:manage:share:edit','#',1),
 (5612,'管理分享删除',5610,2,'','','F','pan:manage:share:delete','#',1),
 (5620,'创建打包',3001,20,'','','F','pan:zip:create','#',1),
 (5621,'查询打包',3001,21,'','','F','pan:zip:list','#',1),
 (5622,'下载打包',3001,22,'','','F','pan:zip:download','#',1);
INSERT IGNORE INTO sys_role_menu(role_id,menu_id) SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id IN(5600,5601,5602,5603,5620,5621,5622) WHERE r.role_key IN('admin','common');
INSERT IGNORE INTO sys_role_menu(role_id,menu_id) SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 5610 AND 5612 WHERE r.role_key='admin';
