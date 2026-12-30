-- Scoped purchases and immutable split snapshots; no real merchant data in seeds.
ALTER TABLE pan_file_grant ADD COLUMN paid_guest_hash VARCHAR(64) CHARACTER SET ascii NULL;
CREATE TABLE pan_paid_session (
 token_hash VARCHAR(64) CHARACTER SET ascii PRIMARY KEY, user_id BIGINT NOT NULL,
 session_hash VARCHAR(64) CHARACTER SET ascii NOT NULL, expires_at DATETIME NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 KEY idx_pan_paid_session_user(user_id,expires_at), KEY idx_pan_paid_session_expiry(expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_paid_config (
 config_id INT PRIMARY KEY, enabled TINYINT NOT NULL DEFAULT 1, platform_bps INT NOT NULL DEFAULT 2000,
 referral_bps INT NOT NULL DEFAULT 500, min_price_cents BIGINT NOT NULL DEFAULT 1,
 max_price_cents BIGINT NOT NULL DEFAULT 1000000, updated_by BIGINT NULL,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_paid_config(config_id) VALUES(1);
CREATE TABLE pan_paid_order (
 order_id VARCHAR(32) CHARACTER SET ascii PRIMARY KEY, buyer_key VARCHAR(80) CHARACTER SET ascii NOT NULL,
 buyer_user_id BIGINT NULL, owner_user_id BIGINT NOT NULL, resource_kind VARCHAR(16) CHARACTER SET ascii NOT NULL,
 resource_ref VARCHAR(64) CHARACTER SET ascii NOT NULL, resource_version BIGINT NOT NULL DEFAULT 0,
 request_key VARCHAR(64) CHARACTER SET ascii NOT NULL, request_hash VARCHAR(64) CHARACTER SET ascii NOT NULL,
 amount_cents BIGINT NOT NULL, pay_type VARCHAR(16) CHARACTER SET ascii NOT NULL, gateway_order VARCHAR(64) CHARACTER SET ascii NULL,
 snapshot_json MEDIUMTEXT NOT NULL, status VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'pending',
 paid_at DATETIME NULL, fulfilled_at DATETIME NULL, attempts INT NOT NULL DEFAULT 0, last_error VARCHAR(200) NOT NULL DEFAULT '',
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_paid_request(buyer_key,request_key), UNIQUE KEY uq_pan_paid_gateway(gateway_order),
 KEY idx_pan_paid_buyer(buyer_key,resource_kind,resource_ref,resource_version,status), KEY idx_pan_paid_owner(owner_user_id,created_at),
 KEY idx_pan_paid_replay(status,attempts)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_paid_grant (
 order_id VARCHAR(32) CHARACTER SET ascii PRIMARY KEY, buyer_key VARCHAR(80) CHARACTER SET ascii NOT NULL,
 resource_kind VARCHAR(16) CHARACTER SET ascii NOT NULL, resource_ref VARCHAR(64) CHARACTER SET ascii NOT NULL,
 resource_version BIGINT NOT NULL, owner_user_id BIGINT NOT NULL, manifest_json MEDIUMTEXT NOT NULL,
 status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'active', revoked_by BIGINT NULL, revoke_reason VARCHAR(200) NOT NULL DEFAULT '',
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 KEY idx_pan_paid_grant_access(buyer_key,resource_kind,resource_ref,resource_version,status)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_paid_split (
 order_id VARCHAR(32) CHARACTER SET ascii NOT NULL, beneficiary VARCHAR(16) CHARACTER SET ascii NOT NULL,
 user_id BIGINT NULL, amount_cents BIGINT NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 PRIMARY KEY(order_id,beneficiary), KEY idx_pan_paid_revenue(user_id,created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_referral_profile (
 user_id BIGINT PRIMARY KEY, code VARCHAR(32) CHARACTER SET ascii NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE KEY uq_pan_referral_code(code)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_referral_link (
 user_id BIGINT PRIMARY KEY, referrer_user_id BIGINT NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, KEY idx_pan_referrer(referrer_user_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT IGNORE INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
(5720,'付费访问与收益',3000,8,'paid','pan/paid','C','pan:paid:list','money',1),
(5721,'资源定价',5720,1,'#',NULL,'F','pan:paid:price','#',1),
(5722,'付费购买',5720,2,'#',NULL,'F','pan:paid:buy','#',1),
(5723,'推荐关系',5720,3,'#',NULL,'F','pan:paid:referral','#',1),
(5730,'付费访问管理',3100,11,'paid','manage/paid','C','pan:paid:manage','money',1),
(5731,'付费配置',5730,1,'#',NULL,'F','pan:paid:configure','#',1),
(5732,'收款核对',5730,2,'#',NULL,'F','pan:paid:reconcile','#',1),
(5733,'授权撤销',5730,3,'#',NULL,'F','pan:paid:revoke','#',1);
INSERT IGNORE INTO sys_role_menu(role_id,menu_id) SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 5720 AND 5723 WHERE r.role_key IN('admin','common');
INSERT IGNORE INTO sys_role_menu(role_id,menu_id) SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 5730 AND 5733 WHERE r.role_key='admin';
