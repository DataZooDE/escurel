//! The crate's shared integration-test binary.
//!
//! Cargo compiles every `tests/*.rs` file into its own executable, each
//! statically linking the whole dependency graph. Files that sit *inside*
//! `tests/suite/` are not targets in their own right, so declaring them as
//! modules here collapses them into one binary.
//!
//! This crate was the workspace's largest single consumer of link time and disk:
//! 18 test files, each linking the runner, the gateway and DuckDB at ~111 MB
//! a piece — 2.2 GB of binaries for 35 tests.
//!
//! Adding a test file: put it in `tests/suite/` and add its `mod` line
//! below. A file that is not listed here is silently not compiled — nothing
//! warns you about it.
//!
//! The layout matters: it must be `tests/suite/main.rs`, not
//! `tests/suite.rs`. A test target's root file resolves `mod x;` against
//! its *own* directory, so `tests/suite.rs` would look for `tests/x.rs`.

mod agent_profile_scopes;
mod agent_token_narrowing;
mod agy_live;
mod autonomy_default;
mod autonomy_gate;
mod cancellable_runs;
mod cascade_lineage;
mod cascade_produced;
mod cascade_trace;
mod chat_turn;
mod claude_live;
mod cli_args;
mod codex_live;
mod concurrent_admission;
mod confirm_unflagged;
mod control_endpoints;
mod delegate_a2a;
mod dispatch_policy;
mod distributed_runtimes;
mod echo_analysis;
mod echo_end_to_end;
mod echo_rows;
mod echo_trigger;
mod frontmatter_key_order;
mod gateway_lost_mid_life;
mod gateway_not_ready;
mod gemini_end_to_end;
mod gemini_live;
mod gemini_malformed_call;
mod harness_allow_status;
mod harness_failure_vs_gateway;
mod healthz;
mod inbox_poll;
mod lineage_end_to_end;
mod loop_controls;
mod manual_start;
mod minted_credential;
mod muse_live;
mod openai_compat;
mod out_of_cluster_runner;
mod packager;
mod page_write_webhook;
mod per_run_actor_identity;
mod plan_mode;
mod promotion_cascades;
mod quota_throttle;
mod reconcile_retry;
mod recover_without_workflows;
mod review_no_op;
mod run_control_subscriber;
mod run_events;
mod run_inject;
mod run_ledger;
mod run_transcript;
mod runner_status;
mod schedule_trigger;
mod schedule_webhook;
mod sigterm_drain;
mod skill_contract_runner;
mod skill_model;
mod support;
mod system_events_not_dispatched;
mod tail_cursor_durability;
mod token_file_rotation;
mod trigger;
mod usage_on_run_finished;
mod workflow_end_to_end;
mod ws_push_wake;

/// A successful local Gemini turn has provider usage, as the real adapter requires.
fn gemini_response(parts: serde_json::Value) -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "candidates": [{ "content": { "parts": parts } }],
        "usageMetadata": {
            "promptTokenCount": 12,
            "candidatesTokenCount": 3,
            "totalTokenCount": 15,
        },
    }))
}

mod skill_improvement_runner;
