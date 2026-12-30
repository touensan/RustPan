-- Account identities use sys_user.user_id. Email verification and OAuth subjects
-- are separate from display names, administrator roles and purchasable plans.
ALTER TABLE sys_user MODIFY email VARCHAR(191) NOT NULL DEFAULT '';

CREATE TABLE pan_account_profile (
    user_id BIGINT PRIMARY KEY,
    email VARCHAR(191) NULL,
    email_verified TINYINT NOT NULL DEFAULT 0,
    locale VARCHAR(12) NOT NULL DEFAULT 'zh-CN',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_verified_email (email)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_oauth_identity (
    identity_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id BIGINT NOT NULL,
    provider VARCHAR(20) CHARACTER SET ascii NOT NULL,
    subject VARCHAR(191) COLLATE utf8mb4_bin NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_oauth_subject (provider,subject),
    KEY idx_pan_oauth_user (user_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_email_challenge (
    challenge_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
    user_id BIGINT NOT NULL DEFAULT 0,
    email VARCHAR(191) NOT NULL,
    purpose VARCHAR(20) CHARACTER SET ascii NOT NULL,
    code_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    attempts INT NOT NULL DEFAULT 0,
    expires_at DATETIME NOT NULL,
    consumed_at DATETIME NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    KEY idx_pan_challenge_lookup (email,purpose,user_id,created_at),
    KEY idx_pan_challenge_expiry (expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_mail_outbox (
    mail_id BIGINT AUTO_INCREMENT PRIMARY KEY,
    user_id BIGINT NOT NULL DEFAULT 0,
    purpose VARCHAR(40) CHARACTER SET ascii NOT NULL,
    payload_cipher MEDIUMTEXT NOT NULL,
    status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'pending',
    attempts INT NOT NULL DEFAULT 0,
    available_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    lease_until DATETIME NULL,
    last_error VARCHAR(120) NOT NULL DEFAULT '',
    sent_at DATETIME NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    KEY idx_pan_mail_pending (status,available_at),
    KEY idx_pan_mail_retention (created_at),
    KEY idx_pan_mail_owner (user_id,created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_mail_template (
    code VARCHAR(40) CHARACTER SET ascii PRIMARY KEY,
    subject VARCHAR(160) NOT NULL,
    body TEXT NOT NULL,
    enabled TINYINT NOT NULL DEFAULT 1,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_mail_template (code,subject,body) VALUES
('verify_code','{{site}} 邮箱验证','您正在进行{{action}}，验证码为 {{code}}，15 分钟内有效。若不是您发起，请忽略本邮件。');

CREATE TABLE pan_account_setting (
    setting_name VARCHAR(40) CHARACTER SET ascii PRIMARY KEY,
    value_cipher MEDIUMTEXT NOT NULL,
    updated_by BIGINT NOT NULL DEFAULT 0,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
INSERT INTO pan_account_setting (setting_name,value_cipher) VALUES ('mail_queue_guard','');

CREATE TABLE pan_oauth_state (
    state_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
    provider VARCHAR(20) CHARACTER SET ascii NOT NULL,
    user_id BIGINT NULL,
    exchange_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NULL,
    expires_at DATETIME NOT NULL,
    claimed_at DATETIME NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE KEY uq_pan_oauth_exchange (exchange_hash),
    KEY idx_pan_oauth_expiry (expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

-- No common-role grants are added to administrator settings. Explicit RBAC
-- grants may be assigned to these function nodes after framework seed/init.
INSERT INTO sys_menu (menu_id,menu_name,parent_id,order_num,path,menu_type,visible,perms,create_by) VALUES
(5301,'网盘账号配置读取',0,1,'','F','1','pan:account:config:view','rustpan'),
(5302,'网盘账号配置修改',0,2,'','F','1','pan:account:config:edit','rustpan'),
(5303,'网盘邮件读取',0,3,'','F','1','pan:mail:list','rustpan'),
(5304,'网盘邮件模板修改',0,4,'','F','1','pan:mail:edit','rustpan'),
(5305,'网盘集成配置读取',0,5,'','F','1','pan:integration:config:view','rustpan'),
(5306,'网盘集成配置修改',0,6,'','F','1','pan:integration:config:edit','rustpan');
