//! `escurel` — operator + agent-style CLI for the Escurel gateway.
//!
//! Pure presentation over [`escurel_client`]: every subcommand maps to
//! one typed RPC, renders the response as JSON (the default, stable
//! contract for scripts and LLM agents) or as a human table
//! (`--format table`). Errors are emitted as JSON on **stderr** with a
//! non-zero exit so a calling agent can branch on them.
//!
//! Commands are grouped gh/aws-style by resource noun:
//!   escurel skill list|export|import
//!   escurel instance list --skill customer
//!   escurel page expand|validate|update <page_id>
//!   escurel link neighbours <page_id>
//!   escurel page blob|snapshots <page_id>
//!   escurel event capture|inbox|list|assign
//!   escurel agent token issue|revoke <agent>
//!   escurel query instance <query_ref> --params '{…}'
//!   escurel chat append|list
//!   escurel session open|apply|close
//!   escurel ingest <file> --content-type <mime>
//!   escurel admin <tenant|audit|quota|…>
//! with two natural top-level verbs (`search`, `resolve`).
//!
//! `--server` / `ESCUREL_SERVER` and `--token` / `ESCUREL_TOKEN` (plus
//! `--token-file` and `--token-stdin`) are global. When no token is set
//! the CLI sends an empty bearer; a server without a verifier (dev mode)
//! ignores it, a server with one rejects it as `Unauthenticated`.

mod admin;
mod agent;
mod backup;
mod connect;
mod convert;
mod export;
mod gateway;
mod json_file;
mod kindfix;
mod local;
mod mcp_stdio;
mod mobile;
mod output;
mod proxy_cmd;
mod skill_io;
mod sync;
mod workflow;

use std::io::Read as _;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{CommandFactory as _, FromArgMatches as _, Parser, Subcommand, parser::ValueSource};
use escurel_client::{AdminClient, Client};
use output::Format;
use serde_json::json;
use zeroize::Zeroizing;

#[derive(Parser, Debug)]
#[command(name = "escurel", about = "CLI for the Escurel gateway", version)]
struct Cli {
    /// HTTP endpoint URL, e.g. `http://127.0.0.1:8080`.
    #[arg(long, env = "ESCUREL_SERVER", global = true)]
    server: Option<String>,
    /// OIDC or local bearer token (prefer `--token-file`, `--token-stdin`, or `ESCUREL_TOKEN` to avoid exposing tokens in process argv).
    #[arg(long, env = "ESCUREL_TOKEN", hide_env_values = true, global = true)]
    token: Option<String>,
    /// Read the bearer token from stdin (trimmed of trailing `\r`/`\n`; keeps secrets off process argv).
    #[arg(long, global = true, conflicts_with = "token_file")]
    token_stdin: bool,
    /// Read the bearer token from a file (trimmed of trailing `\r`/`\n`; keeps secrets off process argv).
    #[arg(
        long,
        global = true,
        value_name = "PATH",
        conflicts_with = "token_stdin"
    )]
    token_file: Option<PathBuf>,
    /// Target workspace name in local multi-workspace mode (`/w/<name>`).
    #[arg(long, env = "ESCUREL_WORKSPACE", global = true)]
    workspace: Option<String>,
    /// Path to `config.toml`.
    #[arg(long, env = "ESCUREL_CONFIG", global = true)]
    config: Option<PathBuf>,
    /// Output format (`json` for gateway commands; `sync`, `mobile`, and `gateway` default to clean human text unless `--json` or `--format json` is passed).
    #[arg(long, value_enum, global = true)]
    format: Option<Format>,
    /// Shorthand for `--format json`.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: CliCommand,
}

#[derive(Subcommand, Debug)]
enum CliCommand {
    /// Run an MCP JSON-RPC 2.0 stdio bridge over stdin/stdout (for Claude Desktop, Claude Code, etc.).
    Mcp(mcp_stdio::McpArgs),
    /// Configure an AI coding client or editor (`claude-code`, `claude-desktop`, `antigravity-desktop`, `agy-cli`, `chatgpt-desktop`, `codex`, `vscode`).
    #[command(subcommand)]
    Connect(connect::ConnectCmd),
    /// Manage the opt-in local Solo `escurel-runner` (`up | down | status | detect | config`).
    #[command(subcommand)]
    Runner(local::RunnerCmd),
    /// Manage per-workspace sync configuration, health, login, migration, and crash recovery.
    #[command(subcommand)]
    Sync(sync::SyncCmd),
    /// Pair and manage mobile companion devices (`pair | status | unpair`).
    #[command(subcommand)]
    Mobile(mobile::MobileCmd),
    /// Pair and link this desktop node to an `escurel-gateway` (`pair | link | status | unpair | export-drop-key | add-sender`).
    #[command(subcommand)]
    Gateway(gateway::GatewayCmd),
    /// Inspect, configure, clear, and test outbound proxy & custom CA settings.
    #[command(subcommand)]
    Proxy(proxy_cmd::ProxyCmd),
    /// Core CLI commands.
    #[command(flatten)]
    Core(Command),
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Initialize local multi-workspace configuration and bearer token.
    Init(local::InitArgs),
    /// Manage named local workspaces (`list | add | use | remove`).
    #[command(subcommand)]
    Workspace(local::WorkspaceCmd),
    /// Start the local `escurel-server` daemon.
    Up(local::UpArgs),
    /// Stop the local `escurel-server` daemon.
    Down(local::DownArgs),
    /// Show local daemon and per-workspace status.
    Status,
    /// Manage the configured embedding provider (`status | set`).
    #[command(subcommand)]
    Embedding(local::EmbeddingCmd),
    /// Remove local Escurel configuration and runtime data (preserves workspace folders by default).
    Uninstall(local::UninstallArgs),
    /// Run local environment and workspace diagnostics.
    Doctor(local::DoctorArgs),
    /// Create a timestamped `.tar.gz` backup of canonical workspace files (`markdown/`, `blobs/`, `config.toml`).
    Backup(backup::BackupArgs),
    /// Restore canonical workspace files (`markdown/`, `blobs/`) from a `.tar.gz` backup archive.
    Restore(backup::RestoreArgs),
    /// Configure ownerless peer cloud sync (`onedrive` or `gdrive`) in `config.toml`.
    #[command(subcommand)]
    Mirror(local::MirrorCmd),
    /// Hybrid vector + FTS search.
    Search(agent::SearchArgs),
    /// Parse a `[[wikilink]]` and look up its target page.
    Resolve { wikilink: String },
    /// Who the gateway takes you for: subject, tenant, admin flag.
    Whoami,
    /// Tier-1 skill catalogue.
    #[command(subcommand)]
    Skill(agent::SkillCmd),
    /// Instances of a skill.
    #[command(subcommand)]
    Instance(agent::InstanceCmd),
    /// Page read / validate / write.
    #[command(subcommand)]
    Page(agent::PageCmd),
    /// Typed link-graph traversal.
    #[command(subcommand)]
    Link(agent::LinkCmd),
    /// Provenance-graph traversal (multi-hop ancestry).
    #[command(subcommand)]
    Provenance(agent::ProvenanceCmd),
    /// Event-sourcing surface: inbox, history, capture, assign.
    #[command(subcommand)]
    Event(agent::EventCmd),
    /// Runs: progress (run-bound bearer), lineage, transcript, tool calls, usage (admin),
    /// mint-token (a person's bearer).
    #[command(subcommand)]
    Run(agent::RunCmd),
    /// Agent profiles for external agents: issue and revoke their tokens.
    #[command(subcommand)]
    Agent(agent::AgentCmd),
    /// Registered runner processes (runtimes): harnesses, labels, online/stale.
    #[command(subcommand)]
    Runtime(agent::RuntimeCmd),
    /// Held writes: the review queue for `autonomy: review` skills.
    #[command(subcommand)]
    Draft(agent::DraftCmd),
    /// Branches: isolated workspaces that merge into the base timeline.
    #[command(subcommand)]
    Branch(agent::BranchCmd),
    /// A run's held writes, decided together (#509).
    #[command(subcommand)]
    Changeset(agent::ChangesetCmd),
    /// Stored queries.
    #[command(subcommand)]
    Query(agent::QueryCmd),
    /// Per-chat-group conversation log.
    #[command(subcommand)]
    Chat(agent::ChatCmd),
    /// Live CRDT co-editing session (open / apply / close).
    #[command(subcommand)]
    Session(agent::SessionCmd),
    /// Upload a document for ingestion into a `document`-backend skill.
    Ingest(agent::IngestArgs),
    /// Export an ACL-readable page as standalone HTML or Markdown + SVG assets.
    Export(export::ExportArgs),
    /// Operator surface (admin-role token required, except `health`).
    #[command(subcommand)]
    Admin(admin::AdminCmd),
    /// Dynamic workflows: invoke, inspect, and stop plan runs.
    #[command(subcommand)]
    Workflow(workflow::WorkflowCmd),
    /// Launch the interactive k9s-style terminal browser.
    Ui,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunOutcome {
    Success,
    ExitFailure,
}

fn outcome_from_ok_field(value: &serde_json::Value) -> RunOutcome {
    if value.get("ok").and_then(serde_json::Value::as_bool) == Some(false) {
        RunOutcome::ExitFailure
    } else {
        RunOutcome::Success
    }
}

fn parse_cli_result(raw_args: Vec<std::ffi::OsString>) -> std::result::Result<Cli, clap::Error> {
    let normalized = export::normalize_export_format_args(raw_args);
    let mut cmd = Cli::command();
    let matches = cmd.try_get_matches_from_mut(normalized)?;
    let token_from_cli = matches.value_source("token") == Some(ValueSource::CommandLine);
    let cli = Cli::from_arg_matches(&matches)?;
    if token_from_cli && (cli.token_stdin || cli.token_file.is_some()) {
        let other = if cli.token_stdin {
            "--token-stdin"
        } else {
            "--token-file <PATH>"
        };
        return Err(cmd.error(
            clap::error::ErrorKind::ArgumentConflict,
            format!("the argument '--token <TOKEN>' cannot be used with '{other}'"),
        ));
    }
    Ok(cli)
}

fn command_reads_stdin(cmd: &CliCommand) -> bool {
    match cmd {
        CliCommand::Mcp(_) => true,
        CliCommand::Proxy(proxy_cmd::ProxyCmd::Set(proxy_cmd::ProxySetArgs {
            password_stdin: true,
            ..
        })) => true,
        CliCommand::Gateway(gateway::GatewayCmd::Pair(gateway::PairArgs {
            stdin: true, ..
        })) => true,
        CliCommand::Core(Command::Page(
            agent::PageCmd::Validate { .. } | agent::PageCmd::Update { .. },
        )) => true,
        CliCommand::Core(Command::Event(agent::EventCmd::Capture(a))) => a.body.is_none(),
        CliCommand::Core(Command::Chat(agent::ChatCmd::Append(a))) => a.content.is_none(),
        CliCommand::Core(Command::Draft(agent::DraftCmd::Create(a))) => a.content.is_none(),
        CliCommand::Core(Command::Session(agent::SessionCmd::Apply(a))) => a.op.is_none(),
        _ => false,
    }
}

fn parse_bearer_token_text(raw: &str, source: &str) -> Result<Zeroizing<String>> {
    let trimmed = raw.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        anyhow::bail!("bearer token from {source} is empty");
    }
    if trimmed.contains(['\r', '\n']) {
        anyhow::bail!("bearer token from {source} must be a single line");
    }
    Ok(Zeroizing::new(trimmed.to_owned()))
}

fn resolve_cli_token(cli: &Cli) -> Result<Option<Zeroizing<String>>> {
    if let Some(path) = cli.token_file.as_deref() {
        let raw = Zeroizing::new(
            std::fs::read_to_string(path)
                .with_context(|| format!("read token file {}", path.display()))?,
        );
        return parse_bearer_token_text(&raw, &format!("token file {}", path.display())).map(Some);
    }
    if cli.token_stdin {
        if command_reads_stdin(&cli.cmd) {
            anyhow::bail!(
                "--token-stdin cannot be used when stdin is already used by this command; \
                 use --token-file <PATH> or ESCUREL_TOKEN instead"
            );
        }
        let mut raw = Zeroizing::new(String::new());
        std::io::stdin()
            .read_to_string(&mut raw)
            .context("read bearer token from stdin")?;
        return parse_bearer_token_text(&raw, "stdin").map(Some);
    }
    Ok(cli.token.clone().map(Zeroizing::new))
}

#[tokio::main]
async fn main() {
    let cli = parse_cli_result(std::env::args_os().collect()).unwrap_or_else(|e| e.exit());
    let defaults_to_human = matches!(
        &cli.cmd,
        CliCommand::Sync(_) | CliCommand::Mobile(_) | CliCommand::Gateway(_)
    );
    let sync_streams_ndjson = matches!(
        &cli.cmd,
        CliCommand::Sync(
            sync::SyncCmd::Login(sync::SyncLoginArgs {
                emit_device_code_json: true,
                ..
            }) | sync::SyncCmd::Set(sync::SyncSetArgs {
                emit_progress_json: true,
                ..
            }) | sync::SyncCmd::Recover(sync::SyncRecoverArgs {
                emit_progress_json: true,
                ..
            })
        )
    );
    let json_explicit = cli.json || cli.format == Some(Format::Json);
    let fmt = if cli.json {
        Format::Json
    } else {
        cli.format.unwrap_or(Format::Json)
    };
    match run(cli).await {
        Ok(RunOutcome::Success) => {}
        Ok(RunOutcome::ExitFailure) => std::process::exit(1),
        Err(e) => {
            // JSON-on-stderr error contract for JSON-default commands; human-default
            // commands (`sync`, `mobile`, `gateway`) emit plain text unless `--json`
            // or `--format json` was requested. Always non-zero exit.
            let msg = output::error_text(&e);
            if defaults_to_human && !json_explicit && !sync_streams_ndjson {
                eprintln!("error: {msg}");
            } else {
                let body = json!({ "error": msg });
                match fmt {
                    Format::Json => eprintln!("{}", serde_json::to_string_pretty(&body).unwrap()),
                    Format::Table => eprintln!("error: {msg}"),
                }
            }
            std::process::exit(1);
        }
    }
}

async fn run(cli: Cli) -> Result<RunOutcome> {
    let json_explicit = cli.json || cli.format == Some(Format::Json);
    let fmt = if cli.json {
        Format::Json
    } else {
        cli.format.unwrap_or(Format::Json)
    };
    let config_path = cli.config.as_deref();
    let resolved_token = resolve_cli_token(&cli)?;

    let cmd = match cli.cmd {
        CliCommand::Mcp(args) => {
            mcp_stdio::run(
                args,
                cli.server.as_deref(),
                resolved_token.as_deref().map(String::as_str),
                cli.workspace.as_deref(),
                config_path,
            )
            .await?;
            return Ok(RunOutcome::Success);
        }
        CliCommand::Connect(cmd) => {
            let value = connect::run(
                cmd,
                cli.server.as_deref(),
                cli.workspace.as_deref(),
                config_path,
            )?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        CliCommand::Runner(cmd) => {
            let value = local::cmd_runner(cmd, cli.workspace.as_deref(), config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        CliCommand::Sync(cmd) => {
            sync::cmd_sync(cmd, cli.workspace.as_deref(), config_path, json_explicit).await?;
            return Ok(RunOutcome::Success);
        }
        CliCommand::Mobile(cmd) => {
            mobile::cmd_mobile(cmd, cli.workspace.as_deref(), config_path, json_explicit)?;
            return Ok(RunOutcome::Success);
        }
        CliCommand::Gateway(cmd) => {
            gateway::cmd_gateway(
                cmd,
                cli.server.as_deref(),
                cli.workspace.as_deref(),
                config_path,
                json_explicit,
            )
            .await?;
            return Ok(RunOutcome::Success);
        }
        CliCommand::Proxy(cmd) => {
            let value = proxy_cmd::cmd_proxy(cmd, config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(outcome_from_ok_field(&value));
        }
        CliCommand::Core(cmd) => cmd,
    };

    match cmd {
        Command::Init(args) => {
            let value = local::cmd_init(args, config_path)?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Workspace(cmd) => {
            let value = local::cmd_workspace(cmd, config_path)?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Up(args) => {
            let value = local::cmd_up(args, config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Down(args) => {
            let value = local::cmd_down(args, config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Status => {
            let value = local::cmd_status(config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Embedding(cmd) => {
            let value = local::cmd_embedding(cmd, config_path)?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Uninstall(args) => {
            let value = local::cmd_uninstall(args, config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Doctor(args) => {
            let value = local::cmd_doctor(args, config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(outcome_from_ok_field(&value));
        }
        Command::Backup(args) => {
            let value = backup::cmd_backup(args, cli.workspace.as_deref(), config_path)?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Restore(args) => {
            let value = backup::cmd_restore(args, cli.workspace.as_deref(), config_path)?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        Command::Mirror(cmd) => {
            let value = local::cmd_mirror(cmd, cli.workspace.as_deref(), config_path).await?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        // `pack verify` is purely LOCAL — dispatched before any client is
        // constructed, so a bogus ESCUREL_SERVER or a malformed
        // ESCUREL_TOKEN cannot block an offline verification.
        Command::Admin(admin::AdminCmd::Pack(admin::PackCmd::Verify { input, manifest })) => {
            let value = admin::verify_pack_local(&input, manifest)?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        // `migrate-kind-files` is purely LOCAL too (a file tree, no gateway).
        Command::Admin(admin::AdminCmd::MigrateKindFiles(args)) => {
            let value = kindfix::run(args)?;
            output::emit(&value, fmt)?;
            return Ok(RunOutcome::Success);
        }
        _ => {}
    }

    let (server, token) = local::resolve_client_target(
        cli.server.as_deref(),
        resolved_token.as_deref().map(String::as_str),
        cli.workspace.as_deref(),
        config_path,
    )?;

    // The admin group dials the admin service; the `ui` subcommand takes
    // over the terminal (raw mode + alternate screen) and never emits
    // JSON; everything else dials the agent service and renders a value.
    // Dial lazily so a bad URL surfaces the same way for every path.
    let value = match cmd {
        // `ui` returns directly: it owns the terminal and produces no value.
        Command::Ui => {
            escurel_tui::run(&server, token).await?;
            return Ok(RunOutcome::Success);
        }
        Command::Admin(cmd) => {
            let mut client = AdminClient::connect(&server, token).await?;
            if let admin::AdminCmd::MigrateKind { timeout_secs, .. }
            | admin::AdminCmd::Rebuild { timeout_secs, .. } = &cmd
            {
                client = client.with_timeout(timeout_secs.map(std::time::Duration::from_secs));
            }
            admin::run(&client, cmd).await?
        }
        Command::Run(agent::RunCmd::Usage(args)) => {
            let client = AdminClient::connect(&server, token).await?;
            agent::usage(&client, args).await?
        }
        Command::Agent(agent::AgentCmd::Token(agent::AgentTokenCmd::Issue { agent, ttl })) => {
            let client = AdminClient::connect(&server, token).await?;
            agent::issue_agent_token(&client, agent, ttl).await?
        }
        Command::Agent(agent::AgentCmd::Token(agent::AgentTokenCmd::Revoke { agent })) => {
            let client = AdminClient::connect(&server, token).await?;
            agent::revoke_agent_tokens(&client, &agent).await?
        }
        Command::Workflow(cmd) => {
            let client = Client::connect(&server, token).await?;
            workflow::run(&client, cmd).await?
        }
        Command::Export(args) => {
            let allow_errors = args.allow_errors;
            let client = Client::connect(&server, token).await?;
            let value = export::cmd_export(&client, &args).await?;
            output::emit(&value, fmt)?;
            if !allow_errors && let Some(msg) = export::export_error_message(&value) {
                anyhow::bail!("{msg}");
            }
            return Ok(RunOutcome::Success);
        }
        other => {
            let fail_on_error = matches!(&other, Command::Ingest(a) if a.fail_on_error);
            let compact_draft_table = matches!(
                (&other, fmt),
                (
                    Command::Draft(agent::DraftCmd::List { full: false, .. }),
                    Format::Table
                )
            );
            let client = Client::connect(&server, token).await?;
            let mut value = agent::run(&client, other).await?;
            if compact_draft_table
                && let Some(drafts) = value
                    .get_mut("drafts")
                    .and_then(serde_json::Value::as_array_mut)
            {
                for d in drafts {
                    if let Some(raw) = d.get("content").and_then(serde_json::Value::as_str) {
                        d["content"] = json!(agent::draft_preview(raw));
                    }
                }
            }
            output::emit(&value, fmt)?;
            if fail_on_error && let Some(msg) = ingest_error_message(&value) {
                anyhow::bail!("{msg}");
            }
            return Ok(RunOutcome::Success);
        }
    };
    output::emit(&value, fmt)?;
    Ok(RunOutcome::Success)
}

/// Inspect an `ingest` response (batch summary or single-file result) and
/// return an error message when `--fail-on-error` should exit non-zero.
fn ingest_error_message(value: &serde_json::Value) -> Option<String> {
    if let Some(failed) = value.get("failed").and_then(serde_json::Value::as_u64)
        && failed > 0
    {
        return Some(format!("{failed} file(s) failed during ingest"));
    }
    let status = value.get("status").and_then(serde_json::Value::as_str);
    let issue = value.get("issue").filter(|v| !v.is_null());
    if matches!(status, Some("no_handler" | "failed" | "error")) || issue.is_some() {
        let status_label = status.unwrap_or("error");
        let detail = issue
            .and_then(|i| {
                let code = i.get("code").and_then(serde_json::Value::as_str);
                let msg = i.get("message").and_then(serde_json::Value::as_str);
                match (code, msg) {
                    (Some(c), Some(m)) => Some(format!("{c}: {m}")),
                    (Some(c), None) => Some(c.to_owned()),
                    (None, Some(m)) => Some(m.to_owned()),
                    (None, None) => None,
                }
            })
            .unwrap_or_default();
        return if detail.is_empty() {
            Some(format!("ingest failed with status `{status_label}`"))
        } else {
            Some(format!(
                "ingest failed with status `{status_label}` ({detail})"
            ))
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::ingest_error_message;

    #[test]
    fn ingest_error_message_detects_batch_and_single_file_failures() {
        assert!(
            ingest_error_message(&json!({ "indexed": 1, "failed": 1 }))
                .unwrap()
                .contains("1 file(s) failed")
        );
        assert_eq!(
            ingest_error_message(&json!({ "indexed": 2, "failed": 0 })),
            None
        );

        let no_handler = json!({
            "event_id": "01TEST",
            "status": "no_handler",
            "issue": {
                "code": "no_handler_skill",
                "message": "no document skill accepts content type 'text/markdown'"
            }
        });
        let msg = ingest_error_message(&no_handler).unwrap();
        assert!(msg.contains("no_handler"), "{msg}");
        assert!(msg.contains("no_handler_skill"), "{msg}");

        assert!(ingest_error_message(&json!({ "status": "failed" })).is_some());
        assert!(ingest_error_message(&json!({ "status": "error" })).is_some());
        assert!(
            ingest_error_message(&json!({
                "status": "materialised",
                "issue": { "code": "truncated", "message": "partial extract" }
            }))
            .is_some()
        );
        assert_eq!(
            ingest_error_message(&json!({
                "status": "materialised",
                "issue": null
            })),
            None
        );
    }

    #[test]
    fn clap_command_tree_has_no_conflicts() {
        use clap::CommandFactory as _;
        super::Cli::command().debug_assert();
    }

    #[test]
    fn parse_cli_accepts_global_server_and_token_after_subcommand_and_enforces_exclusivity() {
        use std::ffi::OsString;
        let to_os = |xs: &[&str]| xs.iter().map(OsString::from).collect::<Vec<_>>();

        let parsed = super::parse_cli_result(to_os(&[
            "escurel",
            "page",
            "expand",
            "markdown/instances/note/a.md",
            "--server",
            "http://127.0.0.1:8080",
            "--token",
            "tok123",
        ]))
        .expect("trailing global --server/--token");
        assert_eq!(parsed.server.as_deref(), Some("http://127.0.0.1:8080"));
        assert_eq!(parsed.token.as_deref(), Some("tok123"));

        assert!(
            super::parse_cli_result(to_os(&[
                "escurel",
                "whoami",
                "--token",
                "a",
                "--token-file",
                "/tmp/t"
            ]))
            .is_err()
        );
        assert!(
            super::parse_cli_result(to_os(&[
                "escurel",
                "whoami",
                "--token",
                "a",
                "--token-stdin"
            ]))
            .is_err()
        );
        assert!(
            super::parse_cli_result(to_os(&[
                "escurel",
                "whoami",
                "--token-file",
                "/tmp/t",
                "--token-stdin"
            ]))
            .is_err()
        );
    }

    #[test]
    fn bearer_token_parser_trims_crlf_and_rejects_empty_or_multiline() {
        assert_eq!(
            super::parse_bearer_token_text("secret-tok\r\n", "stdin")
                .unwrap()
                .as_str(),
            "secret-tok"
        );
        assert!(super::parse_bearer_token_text("\r\n", "stdin").is_err());
        assert!(super::parse_bearer_token_text("line1\nline2\n", "stdin").is_err());
    }

    #[test]
    fn outcome_from_ok_field_maps_false_to_failure() {
        assert_eq!(
            super::outcome_from_ok_field(&json!({ "ok": true })),
            super::RunOutcome::Success
        );
        assert_eq!(
            super::outcome_from_ok_field(&json!({ "ok": false, "error": "boom" })),
            super::RunOutcome::ExitFailure
        );
        assert_eq!(
            super::outcome_from_ok_field(&json!({ "status": "ok" })),
            super::RunOutcome::Success
        );
    }
}
