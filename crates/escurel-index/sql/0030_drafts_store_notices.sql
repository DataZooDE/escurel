-- Drafts: what decoding a store proposal's observed version did that a reviewer should know (the remote store's
-- codec replaced a changed or damaged field block with the accepted fields, a file was deleted in the store, ...).
-- A JSON array of sentences, set by the gateway only. NULL on every member draft.
--
-- Applied ONLY by `Migrator::ensure_draft_store_notices` (presence-checked, CHECKPOINTed, like 0029).
ALTER TABLE drafts ADD COLUMN IF NOT EXISTS notices VARCHAR;
