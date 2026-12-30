-- Retain old once-per-user claim identity, while allowing explicitly distinct
-- claims when a configured per-user limit permits repeated redemption.
ALTER TABLE pan_redeem_code
 ADD starts_at DATETIME NULL,
 ADD per_user_limit INT NOT NULL DEFAULT 1;
ALTER TABLE pan_redeem_use
 ADD claim_key VARCHAR(64) CHARACTER SET ascii NOT NULL DEFAULT 'legacy_once',
 DROP PRIMARY KEY,
 ADD PRIMARY KEY(code_id,user_id,claim_key);
