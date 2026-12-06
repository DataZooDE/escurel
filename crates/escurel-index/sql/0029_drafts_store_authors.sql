-- Drafts: the authors of a store proposal (remote store mirror) who did not edit the file. `authors` (a JSON
-- array of subjects) are people separation of duties treats as authors of the proposal: the people of a refused
-- draft whose write landed late, and the members who filed a proposal that a newer version replaced. Set by the
-- gateway only. NULL on every member draft. From here on `filed_by` holds a JSON array of every member who filed
-- the proposal (a value written before reads as a list of one).
--
-- Applied ONLY by `Migrator::ensure_draft_store_authors` (presence-checked, CHECKPOINTed, like 0024).
ALTER TABLE drafts ADD COLUMN IF NOT EXISTS authors VARCHAR;
