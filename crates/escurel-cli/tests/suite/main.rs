//! The crate's shared integration-test binary.
//!
//! Cargo compiles every `tests/*.rs` file into its own executable, each
//! statically linking the whole dependency graph. Files that sit *inside*
//! `tests/suite/` are not targets in their own right, so declaring them as
//! modules here collapses them into one binary.
//!
//! Every file here drives the real `escurel` binary against a real gateway, so
//! each one linked the full graph (~118 MB) to do it.
//!
//! Adding a test file: put it in `tests/suite/` and add its `mod` line
//! below. A file that is not listed here is silently not compiled — nothing
//! warns you about it.
//!
//! The layout matters: it must be `tests/suite/main.rs`, not
//! `tests/suite.rs`. A test target's root file resolves `mod x;` against
//! its *own* directory, so `tests/suite.rs` would look for `tests/x.rs`.

mod backup_restore;
mod cli_admin_e2e;
mod cli_agent_token_e2e;
mod cli_e2e;
mod cli_ergo;
mod cli_ingest_e2e;
mod cli_kindfix_e2e;
mod cli_parity;
mod cli_session_e2e;
mod cli_workflow_e2e;
mod connect_targets;
mod ingest_smart;
mod local_lifecycle;
mod mcp_stdio;
mod mirror_login_e2e;
#[cfg(unix)]
mod plugin_contract;
mod skill_md_roundtrip;
mod sync_migration;
