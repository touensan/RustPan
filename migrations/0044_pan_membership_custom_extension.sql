-- Custom extensions preserve their storage increment across renewals while
-- duration is still controlled by the membership expiry.
ALTER TABLE pan_membership
  ADD COLUMN addon_storage_bytes BIGINT NOT NULL DEFAULT 0 AFTER storage_bytes;
