-- B3: keep readable scan descriptions and stable legacy identities separate
-- from internal evidence. Manual decisions remain authoritative over rescans.
ALTER TABLE pan_file_scans
  ADD COLUMN description TEXT NULL AFTER reason,
  ADD COLUMN coverage VARCHAR(500) NOT NULL DEFAULT '' AFTER description,
  ADD COLUMN limitations VARCHAR(500) NOT NULL DEFAULT '' AFTER coverage,
  ADD COLUMN legacy_source VARCHAR(80) CHARACTER SET ascii NULL AFTER reviewer_id,
  ADD COLUMN legacy_file_id BIGINT NULL AFTER legacy_source,
  ADD COLUMN legacy_scan_id BIGINT NULL AFTER legacy_file_id,
  ADD COLUMN import_batch CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL AFTER legacy_scan_id;

UPDATE pan_file_scans
SET description=reason,
    coverage=CASE source
      WHEN 'manual' THEN '人工复核结论'
      WHEN 'legacy' THEN '旧系统留存的审核字段'
      WHEN 'ai' THEN '受控提取内容与已配置模型'
      WHEN 'clamav' THEN '配置上限内的ClamAV检测'
      WHEN 'rule' THEN '站点本地审核规则'
      ELSE '配置上限内的本地类型、规则与工具检测'
    END,
    limitations=CASE source
      WHEN 'manual' THEN '后续自动复检不会覆盖人工决定'
      WHEN 'legacy' THEN '历史记录的检测范围以旧系统实际留存为准'
      ELSE '检测结果不代表穷尽所有未知风险'
    END
WHERE COALESCE(description,'')='';

UPDATE pan_file_scans
SET legacy_source='bypan:pango:v1',
    legacy_file_id=CASE WHEN JSON_TYPE(JSON_EXTRACT(evidence_json,'$.legacyFileId')) IN ('INTEGER','DOUBLE') THEN CAST(JSON_UNQUOTE(JSON_EXTRACT(evidence_json,'$.legacyFileId')) AS UNSIGNED) END,
    legacy_scan_id=CASE WHEN JSON_TYPE(JSON_EXTRACT(evidence_json,'$.legacyScanId')) IN ('INTEGER','DOUBLE') THEN CAST(JSON_UNQUOTE(JSON_EXTRACT(evidence_json,'$.legacyScanId')) AS UNSIGNED) END
WHERE source='legacy'
  AND JSON_VALID(evidence_json)=1
  AND JSON_TYPE(JSON_EXTRACT(evidence_json,'$.legacyFileId')) IN ('INTEGER','DOUBLE');

ALTER TABLE pan_file_scans
  ADD UNIQUE KEY uq_pan_file_scans_legacy(legacy_source,legacy_scan_id),
  ADD KEY idx_pan_file_scans_legacy_file(legacy_source,legacy_file_id,scan_id);

CREATE TABLE pan_legacy_description_batch (
  batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
  source VARCHAR(80) CHARACTER SET ascii NOT NULL,
  source_snapshot_at DATETIME NOT NULL,
  source_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  status VARCHAR(20) CHARACTER SET ascii NOT NULL DEFAULT 'running',
  matched_files INT NOT NULL DEFAULT 0,
  inserted_scans INT NOT NULL DEFAULT 0,
  updated_scans INT NOT NULL DEFAULT 0,
  skipped_scans INT NOT NULL DEFAULT 0,
  conflict_scans INT NOT NULL DEFAULT 0,
  error_text VARCHAR(500) NOT NULL DEFAULT '',
  started_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  completed_at DATETIME NULL,
  rolled_back_at DATETIME NULL,
  UNIQUE KEY uq_pan_legacy_description_source(source,source_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE pan_legacy_description_change (
  batch_id CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  scan_id BIGINT NOT NULL,
  action VARCHAR(16) CHARACTER SET ascii NOT NULL,
  before_description MEDIUMTEXT NOT NULL,
  before_reason VARCHAR(1000) NOT NULL,
  before_coverage VARCHAR(500) NOT NULL,
  before_limitations VARCHAR(500) NOT NULL,
  before_legacy_source VARCHAR(80) CHARACTER SET ascii NULL,
  before_legacy_file_id BIGINT NULL,
  before_legacy_scan_id BIGINT NULL,
  before_import_batch CHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL,
  changed_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY(batch_id,scan_id),
  KEY idx_pan_legacy_description_scan(scan_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
