-- 0005 is already part of an initialized test snapshot; extend it append-only.
ALTER TABLE pan_oauth_state
    ADD COLUMN link_user_id BIGINT NULL,
    ADD COLUMN link_token_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NULL;
ALTER TABLE pan_oauth_identity
    ADD UNIQUE KEY uq_pan_oauth_user_provider (user_id,provider);
