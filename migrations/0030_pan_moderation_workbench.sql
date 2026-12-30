-- B4: persist only redacted provider connectivity outcomes. Secrets, endpoints,
-- request payloads and raw provider responses must never enter this table.
CREATE TABLE pan_ai_provider_test (
  test_id BIGINT AUTO_INCREMENT PRIMARY KEY,
  actor_id BIGINT NOT NULL,
  mode VARCHAR(16) CHARACTER SET ascii NOT NULL,
  provider_code VARCHAR(100) NOT NULL,
  protocol VARCHAR(24) CHARACTER SET ascii NOT NULL,
  status VARCHAR(16) CHARACTER SET ascii NOT NULL,
  latency_ms INT NOT NULL DEFAULT 0,
  decision_status VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT '',
  risk_score DOUBLE NULL,
  description VARCHAR(500) NOT NULL DEFAULT '',
  error_code VARCHAR(100) CHARACTER SET ascii NOT NULL DEFAULT '',
  created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  KEY idx_pan_ai_provider_test_created(created_at,test_id),
  KEY idx_pan_ai_provider_test_provider(provider_code,test_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
