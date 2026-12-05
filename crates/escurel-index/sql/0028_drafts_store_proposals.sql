-- Drafts: store proposals (remote store mirror). `origin` is NULL (or 'member') for a draft a member filed and
-- 'store' for a direct edit found in the remote store; there is at most one open draft per origin and page.
-- `editors` (a JSON array) are the remote store's account ids of every version from the accepted one to the
-- observed one, plus a member who filed the edit under their own name; `editors_complete` is true only when every
-- one of those versions was read with an author. `filed_by` is the member who filed an edit whose editors are not
-- all known. Set by the gateway only. NULL on every member draft.
--
-- Applied ONLY by `Migrator::ensure_draft_store_proposals` (presence-checked, CHECKPOINTed, like 0024).
ALTER TABLE drafts ADD COLUMN IF NOT EXISTS origin VARCHAR;
ALTER TABLE drafts ADD COLUMN IF NOT EXISTS editors VARCHAR;
ALTER TABLE drafts ADD COLUMN IF NOT EXISTS editors_complete BOOLEAN;
ALTER TABLE drafts ADD COLUMN IF NOT EXISTS filed_by VARCHAR;
