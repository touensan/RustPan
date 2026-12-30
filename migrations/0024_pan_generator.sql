-- Persistent selection/comment/JSON-name/order overrides. Physical types stay live schema truth.
CREATE TABLE gen_table_column (
 column_id BIGINT UNSIGNED PRIMARY KEY AUTO_INCREMENT,
 table_id BIGINT UNSIGNED NOT NULL,column_name VARCHAR(64) NOT NULL,
 column_comment VARCHAR(255) NOT NULL DEFAULT '',json_field VARCHAR(64) NOT NULL,
 is_list CHAR(1) NOT NULL DEFAULT '1',sort INT NOT NULL DEFAULT 1,
 updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
 UNIQUE KEY uk_gen_column(table_id,column_name),INDEX idx_gen_column_sort(table_id,sort)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
