-- B5: bind the requested post-upload sharing policy to the durable session.
-- Extraction codes are hashed before persistence; plaintext is never stored.
ALTER TABLE pan_upload_sessions
  ADD COLUMN target_visibility VARCHAR(16) CHARACTER SET ascii NULL AFTER max_overage_cents,
  ADD COLUMN target_password_hash VARCHAR(100) CHARACTER SET ascii NULL AFTER target_visibility;
