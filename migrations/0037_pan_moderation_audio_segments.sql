-- Audio and video-audio moderation can span more than one worker lease. Keep
-- each completed contiguous segment so a retry resumes missing work instead of
-- starting from the beginning or releasing a partially inspected file.
CREATE TABLE pan_moderation_audio_segments (
  file_id CHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  object_digest CHAR(64) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  segment_index INT NOT NULL,
  start_seconds DOUBLE NOT NULL,
  duration_seconds DOUBLE NOT NULL,
  status VARCHAR(24) CHARACTER SET ascii NOT NULL DEFAULT 'retry_wait',
  attempts INT NOT NULL DEFAULT 0,
  transcript MEDIUMTEXT NOT NULL,
  provider VARCHAR(100) NOT NULL DEFAULT '',
  method VARCHAR(40) CHARACTER SET ascii NOT NULL DEFAULT '',
  last_error VARCHAR(500) NOT NULL DEFAULT '',
  created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (file_id,object_digest,segment_index),
  KEY idx_pan_audio_segment_resume(file_id,object_digest,status,segment_index)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
