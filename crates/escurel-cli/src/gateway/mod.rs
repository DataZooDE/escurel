//! Cloud gateway pairing & outbound relay (`escurel gateway pair | link | status | unpair | export-drop-key | add-sender`).
//!
//! Reuses `escurel-link-adapter`, `escurel-offline-drop`, and `datazoo-link-node` directly
//! with zero protocol reimplementation:
//! - `pair`: normalizes `escurel-pair://v2?...`, claims pairing via `PairingClient`, displays
//!   the 6-digit SAS code, waits for local + Console confirmation, persists `enrollment.json`
//!   (`0600`) and generates an RFC 9180 HPKE keypair bound to `(node_id, enrollment_gen)`.
//! - `link`: maintains an outbound WSS relay forwarding `/w/{ws}/mcp`, SSE hints, and chunked
//!   ingest to the live local `escurel-server` (via `local::resolve_local_info` + `.no_proxy()`),
//!   propagating verified assertion identity headers so team workspaces enforce two-person
//!   approval (`self_review`). Relayed chunked ingests are forwarded into local `escurel-server`
//!   `/w/{ws}/ingest/upload` **before** returning a signed receipt. Automatically runs
//!   serialized, paginated `OfflineDropDrainer` (revocation-first barrier + HPKE decrypt +
//!   idempotent ingest + owner-signed receipt) on connect, wake, and periodic retry tick.
//! - `export-drop-key`: exports this desktop's HPKE public descriptor + owner ES256 receipt
//!   signing public key so mobile companions can pin both keys.
//! - `add-sender`: registers an authorized sender device public key (`0600` atomic store)
//!   required by `OfflineDropDrainer` to verify sender signatures and subject binding.
//! - `status`: reports enrollment metadata, HPKE + owner key descriptors, pending SAS, and relay state.
//! - `unpair`: stops any running relay process and wipes enrollment/key material (`0600` files)
//!   without touching local knowledge base files.

mod config;
mod drain;
mod drop_keys;
mod forwarding;
mod link;
mod local_http;
mod pair;
#[cfg(test)]
mod tests;

use std::path::Path;

use anyhow::Result;
use clap::Subcommand;

use crate::local;
use config::GatewayPaths;
use drop_keys::{cmd_add_sender, cmd_export_drop_key};
use link::cmd_link;
use pair::{cmd_pair, cmd_set_workspaces, cmd_status, cmd_unpair};

// Preserve 100% public & `pub(crate)` API compatibility on `gateway::*`.
#[allow(unused_imports)]
pub use config::CliApprovalMode;
#[allow(unused_imports)]
pub(crate) use drain::canonical_node_auth_message;
pub use drop_keys::AddSenderArgs;
pub use link::LinkArgs;
#[allow(unused_imports)]
pub(crate) use local_http::build_local_ingest_payload;
#[allow(unused_imports)]
pub use local_http::{GATEWAY_GROUPS_HEADER, GATEWAY_SUBJECT_HEADER, GATEWAY_TENANT_HEADER};
pub use pair::{PairArgs, SetWorkspacesArgs};

#[derive(Subcommand, Debug)]
pub enum GatewayCmd {
    /// Pair this desktop node with an `escurel-gateway` (use `--stdin` to keep the secret off argv).
    Pair(PairArgs),
    /// Maintain the outbound WSS relay link and drain offline HPKE drops into local `escurel-server`.
    Link(LinkArgs),
    /// Export this desktop's HPKE public key and owner receipt-signing key descriptor.
    ExportDropKey,
    /// Update the local knowledge bases exposed through this desktop's Cloud Gateway link.
    SetWorkspaces(SetWorkspacesArgs),
    /// Register an authorized sender device public key for offline HPKE drop verification.
    AddSender(AddSenderArgs),
    /// Show current cloud gateway pairing, HPKE key descriptor, and relay status.
    Status,
    /// Stop the relay link and wipe local gateway enrollment keys (keeps your notes untouched).
    Unpair,
}

pub async fn cmd_gateway(
    cmd: GatewayCmd,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_output: bool,
) -> Result<()> {
    let cfg_path = local::resolve_config_path(cli_config).ok();
    let cfg = cfg_path
        .as_deref()
        .filter(|p| p.exists())
        .and_then(|p| local::load_config(p).ok());
    let data_dir = local::resolve_data_dir(cfg.as_ref())?;
    let paths = GatewayPaths::new(&data_dir);

    match cmd {
        GatewayCmd::Pair(args) => {
            cmd_pair(args, cli_workspace, cfg.as_ref(), &paths, json_output).await
        }
        GatewayCmd::Link(args) => {
            cmd_link(
                args,
                cli_server,
                cli_workspace,
                cli_config,
                cfg.as_ref(),
                &paths,
            )
            .await
        }
        GatewayCmd::ExportDropKey => cmd_export_drop_key(&paths, json_output),
        GatewayCmd::SetWorkspaces(args) => cmd_set_workspaces(args, &paths, json_output),
        GatewayCmd::AddSender(args) => cmd_add_sender(&paths, args, json_output),
        GatewayCmd::Status => cmd_status(&paths, json_output),
        GatewayCmd::Unpair => cmd_unpair(&paths, json_output),
    }
}
