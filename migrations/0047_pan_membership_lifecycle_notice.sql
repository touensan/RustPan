-- Durable order-mail idempotency. Existing fulfilled orders are marked as
-- historical so enabling this feature never floods the administrator.
CREATE TABLE pan_order_mail_notice (
 order_id VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
 user_id BIGINT NOT NULL,
 status VARCHAR(16) CHARACTER SET ascii NOT NULL DEFAULT 'queued',
 outbox_mail_id BIGINT NULL,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 KEY idx_pan_order_mail_status(status,created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

INSERT INTO pan_order_mail_notice(order_id,user_id,status)
SELECT order_id,user_id,'historical' FROM pan_billing_order WHERE status='fulfilled';
