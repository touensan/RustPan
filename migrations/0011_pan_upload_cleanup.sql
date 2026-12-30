-- Append after the A1-pinned file schema; preserve executed migration checksums.
ALTER TABLE pan_upload_sessions ADD COLUMN cleaned_at DATETIME NULL AFTER lease_until;
