-- Billing is separate from gateway receipts and RBAC. Amounts are integer cents.
ALTER TABLE pan_file_groups ADD COLUMN allow_api TINYINT NOT NULL DEFAULT 1,
 ADD COLUMN storage_pool VARCHAR(40) CHARACTER SET ascii NOT NULL DEFAULT 'free_local',
 ADD COLUMN overage_cents_per_gib BIGINT NOT NULL DEFAULT 0;
UPDATE pan_file_groups SET allow_api=0 WHERE group_id=2;
CREATE TABLE pan_billing_plan (
 plan_id BIGINT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(80) NOT NULL, description VARCHAR(1000) NOT NULL DEFAULT '',
 group_id BIGINT NOT NULL, price_cents BIGINT NOT NULL, period_unit VARCHAR(16) CHARACTER SET ascii NOT NULL,
 period_count INT NOT NULL DEFAULT 1, stackable TINYINT NOT NULL DEFAULT 1, is_paid TINYINT NOT NULL DEFAULT 1,
 upload_size BIGINT NOT NULL DEFAULT 0, storage_bytes BIGINT NOT NULL DEFAULT 0, enabled TINYINT NOT NULL DEFAULT 1,
 sort_order INT NOT NULL DEFAULT 0, updated_by BIGINT NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_billing_order (
 order_id VARCHAR(32) CHARACTER SET ascii PRIMARY KEY, user_id BIGINT NOT NULL,
 request_key VARCHAR(64) CHARACTER SET ascii NOT NULL, request_hash VARCHAR(64) CHARACTER SET ascii NOT NULL,
 kind VARCHAR(24) CHARACTER SET ascii NOT NULL, plan_id BIGINT NULL, cycles INT NOT NULL DEFAULT 1,
 amount_cents BIGINT NOT NULL, pay_type VARCHAR(16) CHARACTER SET ascii NOT NULL,
 gateway_order VARCHAR(64) CHARACTER SET ascii NULL, snapshot_json MEDIUMTEXT NOT NULL,
 status VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'pending', paid_at DATETIME NULL,
 fulfilled_at DATETIME NULL, last_error VARCHAR(200) NOT NULL DEFAULT '', attempts INT NOT NULL DEFAULT 0,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_billing_request(user_id,request_key), UNIQUE KEY uq_pan_billing_gateway(gateway_order),
 KEY idx_pan_billing_user(user_id,created_at), KEY idx_pan_billing_replay(status,updated_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_wallet (
 user_id BIGINT PRIMARY KEY, balance_cents BIGINT NOT NULL DEFAULT 0,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_wallet_ledger (
 ledger_id BIGINT AUTO_INCREMENT PRIMARY KEY, user_id BIGINT NOT NULL,
 delta_cents BIGINT NOT NULL, balance_after BIGINT NOT NULL, event_key VARCHAR(120) CHARACTER SET ascii NOT NULL,
 kind VARCHAR(24) CHARACTER SET ascii NOT NULL, source_ref VARCHAR(80) CHARACTER SET ascii NOT NULL,
 actor_user_id BIGINT NULL, note VARCHAR(200) NOT NULL DEFAULT '', created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_wallet_event(user_id,event_key), KEY idx_pan_wallet_user(user_id,ledger_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_membership (
 user_id BIGINT PRIMARY KEY, group_id BIGINT NOT NULL, plan_id BIGINT NULL, status VARCHAR(16) CHARACTER SET ascii NOT NULL,
 starts_at DATETIME NOT NULL, expires_at DATETIME NULL, paid TINYINT NOT NULL DEFAULT 0,
 upload_size BIGINT NOT NULL DEFAULT 0, storage_bytes BIGINT NOT NULL DEFAULT 0,
 last_order_id VARCHAR(32) CHARACTER SET ascii NULL, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 KEY idx_pan_membership_expiry(status,expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_billing_event (
 event_id BIGINT AUTO_INCREMENT PRIMARY KEY, event_key VARCHAR(120) CHARACTER SET ascii NOT NULL,
 user_id BIGINT NOT NULL, order_id VARCHAR(32) CHARACTER SET ascii NULL, action VARCHAR(40) CHARACTER SET ascii NOT NULL,
 actor_user_id BIGINT NULL, detail_json MEDIUMTEXT NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_billing_event(event_key), KEY idx_pan_billing_event_user(user_id,event_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_redeem_code (
 code_id BIGINT AUTO_INCREMENT PRIMARY KEY, code_hash VARCHAR(64) CHARACTER SET ascii NOT NULL,
 code_hint VARCHAR(12) NOT NULL, kind VARCHAR(16) CHARACTER SET ascii NOT NULL, amount_cents BIGINT NOT NULL DEFAULT 0,
 plan_id BIGINT NULL, cycles INT NOT NULL DEFAULT 1, snapshot_json MEDIUMTEXT NOT NULL,
 max_uses INT NOT NULL DEFAULT 1, used_count INT NOT NULL DEFAULT 0, enabled TINYINT NOT NULL DEFAULT 1,
 expires_at DATETIME NULL, created_by BIGINT NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE KEY uq_pan_redeem_hash(code_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE TABLE pan_redeem_use (
 code_id BIGINT NOT NULL, user_id BIGINT NOT NULL, order_id VARCHAR(32) CHARACTER SET ascii NOT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY(code_id,user_id), UNIQUE KEY uq_pan_redeem_order(order_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT IGNORE INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,menu_type,perms,icon,is_cache) VALUES
(5700,'套餐与余额',3000,7,'billing','pan/billing','C','pan:billing:list','shopping',1),
(5701,'购买与兑换',5700,1,'#',NULL,'F','pan:billing:buy','#',1),
(5710,'交易与权益',3100,10,'billing','manage/billing','C','pan:billing:manage','money',1),
(5711,'套餐与用户组配置',5710,1,'#',NULL,'F','pan:billing:configure','#',1),
(5712,'余额与订阅维护',5710,2,'#',NULL,'F','pan:billing:adjust','#',1),
(5713,'订单核对重放',5710,3,'#',NULL,'F','pan:billing:reconcile','#',1),
(5714,'兑换码管理',5710,4,'#',NULL,'F','pan:billing:redeem','#',1);
INSERT IGNORE INTO sys_role_menu(role_id,menu_id) SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id IN (5700,5701) WHERE r.role_key IN ('admin','common');
INSERT IGNORE INTO sys_role_menu(role_id,menu_id) SELECT r.role_id,m.menu_id FROM sys_role r JOIN sys_menu m ON m.menu_id BETWEEN 5710 AND 5714 WHERE r.role_key='admin';
