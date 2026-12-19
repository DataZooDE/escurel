-- Stage 1 of the v1 schema migration: enable auto-install for
-- known DuckDB extensions and force-install + force-load
-- `duckir` + `fts`.
--
-- Why explicit INSTALL + LOAD if autoload + autoinstall are on?
--
-- - `autoload_known_extensions` triggers on core function/type
--   references in queries, not on `USING DUCKIR_VSS` DDL tokens or
--   community extensions.
-- - `autoinstall_known_extensions` does not fire on `LOAD` alone
--   against a host that has never installed the extension.
--
-- INSTALL is idempotent (no-op if already present), so this works
-- on both fresh CI runners and laptops with a populated extension
-- cache. Substrate deployments bake the binaries into the golden
-- image — both INSTALL and LOAD find them on disk and never
-- touch the network.
SET autoinstall_known_extensions = true;
SET autoload_known_extensions    = true;

INSTALL duckir FROM community;
LOAD duckir;

INSTALL fts;
LOAD fts;
