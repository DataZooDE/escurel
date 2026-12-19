//! `escurel-server` — the deployable single-binary gateway.
//!
//! 12-factor entry point (CLAUDE.md principle 3): read the
//! `ESCUREL_*` config surface from the environment (over an optional
//! TOML base at `$ESCUREL_CONFIG`), build the real backends, bind the
//! HTTP (`8080`) listener, and run until `SIGTERM` /
//! `SIGINT`. JSON structured logs go to stdout via
//! `escurel_obs::init_telemetry` (installed inside `serve`).
//!
//! Exit codes: `0` on clean shutdown; `1` on a fatal config / wiring
//! error before the server is up.

use std::path::Path;

use escurel_server::{EscurelConfig, selfpack};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            // Telemetry may or may not be installed yet (a config
            // error can happen before `serve` installs the subscriber),
            // so log to stderr unconditionally as well as via tracing.
            eprintln!("escurel-server: fatal: {e}");
            tracing::error!(error = %e, "escurel-server failed to start");
            std::process::ExitCode::FAILURE
        }
    }
}

const HELP: &str = "\
escurel-server: the escurel knowledge-base gateway (single binary, 12-factor).

USAGE
    escurel-server                  run the gateway (configured ONLY through the environment)
    escurel-server --local [--config <path>] [--confirm-reembed]  run in local multi-workspace mode (`ESCUREL_MODE=local`)
    escurel-server pack|info|unpack  self-packaging: fold a markdown corpus into a copy of this binary
    escurel-server --help | --version
    escurel-server --print-config-keys   print the generated environment table (docs/deploy/env.md)
    escurel-server lake-upgrade [--dry-run] [--to N]  re-pin a DuckLake manifest one declared-compatible schema version behind;
                                         --to N walks it BACK to compatible version N (stop the writer first)
    escurel-server events-copy [--apply] [--tables events,drafts,chat]  copy this tenant's escurel_events / escurel_drafts /
                                         escurel_chat_messages from the catalog Postgres into the lake (dry run unless --apply;
                                         stop the writer first; the Postgres rows are never touched)
    escurel-server store-check      check the remote folder the ESCUREL_MIRROR_* settings name before a deployment
                                         switches to it: whose it is (empty / ours / other_owner / foreign_files) and the
                                         start probe; claims nothing, opens no ledger, needs no data dir. Prints one JSON
                                         line {ok, target, folder, foreign_files, probe, code, message}; exit 0 usable,
                                         1 not usable, 2 usage or configuration error

CONFIGURATION (environment; the full table with defaults is docs/deploy/env.md, generated from the code)
    ESCUREL_SERVER_DATA_DIR            data volume (default /data); lanes + index live under tenants/<tenant>/
    ESCUREL_SERVER_LISTEN_HTTP         HTTP listen address (default 0.0.0.0:8080)
    ESCUREL_OBSERVABILITY_METRICS_LISTEN  /metrics listen address (default 0.0.0.0:9090; empty disables)
    ESCUREL_AUTH_OIDC_ISSUER           OIDC issuer; UNSET means unauthenticated dev mode
    ESCUREL_EMBEDDING_PROVIDER         zero | gemini (default; no key = zero) | embeddinggemma (ONLY in a build with the
                                       `embeddinggemma` cargo feature: the default binary and the image refuse to boot with it)
    ESCUREL_EGRESS_*                   outbound connector policy (loopback opt-in, size/time/rate caps)

OPERATIONS
    GET /healthz   liveness (dependency-free)        GET /version   build version
    GET /readyz    readiness (200 even while a tenant is QUARANTINED: read the body/header)
    GET /metrics   Prometheus (on the metrics listener)

UPGRADING ACROSS A BREAKING RELEASE
    A tenant holding pages with the removed `type:` key boots QUARANTINED and serves only the
    migration tool. See docs/deploy/kind-migration.md (`escurel admin migrate-kind`).
";

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Self-packaging subcommands (ADR-0011). `pack` folds a markdown
    // corpus into a copy of this binary; `info` / `unpack` introspect the
    // bundle a bundled binary carries. Any other first arg (or none) falls
    // through to the server.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("pack") => return cmd_pack(&args[2..]),
        Some("info") => return cmd_info(),
        Some("unpack") => return cmd_unpack(&args[2..]),
        Some("lake-upgrade") => return cmd_lake_upgrade(&args[2..]).await,
        Some("events-copy") => return cmd_events_copy(&args[2..]).await,
        Some("inspect-db") => return cmd_inspect_db(&args[2..]),
        Some("store-check") => {
            let (code, line) =
                escurel_server::store_check::run(&args[2..], &escurel_server::config::OsEnv).await;
            {
                use std::io::Write as _;
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{line}");
                let _ = out.flush();
            }
            std::process::exit(i32::from(code));
        }
        _ => {}
    }

    let mut local_flag = false;
    let mut confirm_reembed = false;
    let mut config_flag: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" | "help" => {
                print!("{HELP}");
                return Ok(());
            }
            "--print-config-keys" => {
                print!("{}", escurel_server::config_keys::render_markdown());
                return Ok(());
            }
            "--version" | "-V" => {
                let v = std::env::var("VERSION")
                    .or_else(|_| std::env::var("ESCUREL_VERSION"))
                    .unwrap_or_else(|_| "0.0.0-dev".to_owned());
                println!("escurel-server {v}");
                return Ok(());
            }
            "--local" => {
                local_flag = true;
                i += 1;
            }
            "--confirm-reembed" => {
                confirm_reembed = true;
                i += 1;
            }
            "--config" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("escurel-server: `--config` requires a path");
                    std::process::exit(2);
                };
                config_flag = Some(val.clone());
                i += 2;
            }
            other => {
                if let Some(val) = other.strip_prefix("--config=") {
                    config_flag = Some(val.to_owned());
                    i += 1;
                } else {
                    eprintln!(
                        "escurel-server: unknown option `{other}` (try `escurel-server --help`)"
                    );
                    std::process::exit(2);
                }
            }
        }
    }

    let auto_local_config = if local_flag
        && config_flag.is_none()
        && std::env::var("ESCUREL_CONFIG")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .is_none()
    {
        escurel_server::local_mode::default_config_path(&escurel_server::config::OsEnv)
            .filter(|p| p.exists())
            .map(|p| p.display().to_string())
    } else {
        None
    };

    struct CliOverlayEnv {
        mode: Option<&'static str>,
        config_path: Option<String>,
        confirm_reembed: bool,
    }
    impl escurel_server::config::EnvSource for CliOverlayEnv {
        fn get(&self, key: &str) -> Option<String> {
            match key {
                "ESCUREL_MODE" => self
                    .mode
                    .map(str::to_owned)
                    .or_else(|| escurel_server::config::OsEnv.get(key)),
                "ESCUREL_CONFIG" => self
                    .config_path
                    .clone()
                    .or_else(|| escurel_server::config::OsEnv.get(key)),
                "ESCUREL_LOCAL_CONFIRM_REEMBED" if self.confirm_reembed => Some("true".to_owned()),
                _ => escurel_server::config::OsEnv.get(key),
            }
        }
    }
    let env_overlay = CliOverlayEnv {
        mode: local_flag.then_some("local"),
        config_path: config_flag.or(auto_local_config),
        confirm_reembed,
    };

    let mut config = EscurelConfig::from_source(&env_overlay)?;
    // Self-packaging seed (ADR-0011): if this binary carries an embedded
    // corpus and no explicit `ESCUREL_SEED_DIR` was given, extract it and
    // seed the tenant from it at boot (the existing, idempotent seed path).
    // Explicit seed dir wins (explicit over implicit).
    if config.seed_dir.is_none()
        && let Some(bundle) = selfpack::bundle_in_current_exe()?
    {
        let dir = config.data_dir.join(".embedded-corpus");
        selfpack::unpack(&bundle, &dir)?;
        let n = selfpack::list_bundle(&bundle).map(|e| e.len()).unwrap_or(0);
        eprintln!("escurel-server: seeding tenant from embedded corpus ({n} file(s))");
        config.seed_dir = Some(dir);
    }

    // `build` installs telemetry inside `serve`, so the first
    // structured log line is emitted from there. Surface the bound
    // addresses for operator visibility once we're up.
    let booted = config.build().await?;
    let mut handle = booted.handle;
    let refresh_handle = booted.refresh_handle;
    let publish_handle = booted.publish_handle;
    // The single-writer lease (#371) and local server.lock must outlive
    // every write this process serves; they drop only after the drain below.
    let _writer_lease = booted.writer_lease;
    let _local_lock = booted.local_lock;

    tracing::info!(
        http = %handle.local_addr,
        metrics = ?handle.metrics_addr,
        version = %config.version,
        env = %config.env,
        tenant = %config.tenant,
        embedder_loaded = booted.embedder.is_loaded(),
        "escurel-server up"
    );
    // Also print to stdout so a bare `escurel-server` run (or a test
    // spawning the binary) can observe the bound HTTP address without
    // a tracing subscriber configured for the caller.
    println!("escurel-server listening http={}", handle.local_addr);

    tokio::select! {
        _ = wait_for_shutdown() => {}
        _ = handle.wait_for_shutdown_request() => {}
    }

    tracing::info!("escurel-server received shutdown signal; draining");
    // A ducklake reader's RefreshTask must stop alongside the HTTP/metrics
    // listeners — otherwise the poll loop outlives everything else on a
    // graceful stop.
    if let Some(refresh) = refresh_handle {
        refresh.shutdown().await;
    }
    // A ducklake writer's optional periodic PublishTask (PR 7) must stop
    // alongside everything else, same reasoning as the reader's
    // RefreshTask above.
    if let Some(publish) = publish_handle {
        publish.shutdown().await;
    }
    handle.shutdown().await;
    Ok(())
}

/// `--flag value` lookup in a raw argv slice.
fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// `escurel-server pack --in <dir> --out <bin> [--allow-secrets]` — fold a
/// markdown corpus into a copy of this binary (ADR-0011).
fn cmd_pack(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let in_dir = flag(args, "--in").ok_or("pack: --in <dir> is required")?;
    let out = flag(args, "--out").ok_or("pack: --out <file> is required")?;
    let allow_secrets = args.iter().any(|a| a == "--allow-secrets");

    let exe = std::fs::read(std::env::current_exe()?)?;
    let base = selfpack::base_image(&exe);
    let bundle = selfpack::build_bundle(Path::new(&in_dir), allow_secrets)?;
    let out_bytes = selfpack::append_bundle(base, &bundle);
    std::fs::write(&out, &out_bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755))?;
    }
    let n = selfpack::list_bundle(&bundle).map(|e| e.len()).unwrap_or(0);
    println!(
        "packed {n} file(s) from {in_dir} into {out} ({} bytes)",
        out_bytes.len()
    );
    Ok(())
}

/// `escurel-server info` — report the bundle this binary carries.
fn cmd_info() -> Result<(), Box<dyn std::error::Error>> {
    match selfpack::bundle_in_current_exe()? {
        Some(bundle) => {
            let entries = selfpack::list_bundle(&bundle)?;
            println!("bundle: {} file(s)", entries.len());
            for (path, size) in entries {
                println!("  {path} ({size} bytes)");
            }
        }
        None => println!("no bundle: this is an unpacked escurel-server"),
    }
    Ok(())
}

/// `escurel-server unpack --to <dir>` — extract this binary's bundle.
fn cmd_unpack(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let to = flag(args, "--to").ok_or("unpack: --to <dir> is required")?;
    match selfpack::bundle_in_current_exe()? {
        Some(bundle) => {
            selfpack::unpack(&bundle, Path::new(&to))?;
            println!("unpacked bundle to {to}");
            Ok(())
        }
        None => Err("no bundle to unpack (this is an unpacked escurel-server)".into()),
    }
}

/// Block until SIGTERM (the orchestrator's graceful-stop signal) or SIGINT
/// (Ctrl-C in a dev shell). On non-unix targets, only Ctrl-C.
#[cfg(unix)]
async fn wait_for_shutdown() {
    use tokio::signal::unix::{SignalKind, signal};

    let mut sigterm = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    let mut sigint = signal(SignalKind::interrupt()).expect("install SIGINT handler");
    tokio::select! {
        _ = sigterm.recv() => {}
        _ = sigint.recv() => {}
    }
}

#[cfg(not(unix))]
async fn wait_for_shutdown() {
    let _ = tokio::signal::ctrl_c().await;
}

/// `escurel-server inspect-db <path>` — read-only inspection of local ephemeral
/// table counts (`drafts`, `chat_messages`, `external_credentials`) for `escurel restore`.
fn cmd_inspect_db(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = args
        .first()
        .ok_or("inspect-db: <db_path> argument is required")?;
    let cfg = duckdb::Config::default().access_mode(duckdb::AccessMode::ReadOnly)?;
    let conn = duckdb::Connection::open_with_flags(db_path, cfg)?;
    let count_table = |table: &str| -> u64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
            r.get::<_, i64>(0)
        })
        .ok()
        .and_then(|n| u64::try_from(n).ok())
        .unwrap_or(0)
    };
    let report = serde_json::json!({
        "drafts": count_table("drafts"),
        "chat_messages": count_table("chat_messages"),
        "external_credentials": count_table("external_credentials"),
    });
    println!("{report}");
    Ok(())
}

/// `escurel-server events-copy [--apply] [--tables events,drafts,chat]`: copy the configured tenant's append
/// surfaces from the Postgres tables in the lake catalog's database into the lake, so that switching
/// `ESCUREL_EVENTS_BACKEND` / `ESCUREL_CHAT_BACKEND` to `ducklake` does not orphan the existing rows. Configured
/// through the same `ESCUREL_*` environment as the server; prints the report as JSON on stdout.
///
/// A dry run unless `--apply`; never modifies the Postgres rows; idempotent. Stopped-writer semantics like
/// `lake-upgrade`: an applied run takes the single-writer lease and refuses while a writer holds it.
async fn cmd_events_copy(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use escurel_index::snapshot::{CopyTable, EventsCopyOptions};
    let mut apply = false;
    let mut tables: Vec<CopyTable> = CopyTable::ALL.to_vec();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--apply" => apply = true,
            "--dry-run" => apply = false,
            "--tables" => {
                let v = it
                    .next()
                    .ok_or("events-copy: --tables needs a list (events,drafts,chat)")?;
                tables = v
                    .split(',')
                    .map(|t| {
                        CopyTable::parse(t.trim()).ok_or_else(|| {
                            format!("events-copy: unknown table `{t}` (events, drafts, chat)")
                        })
                    })
                    .collect::<Result<_, _>>()?;
            }
            other => {
                return Err(format!(
                    "events-copy: unknown argument `{other}` (only --apply, --dry-run and --tables a,b)"
                )
                .into());
            }
        }
    }
    let config = EscurelConfig::from_env()?;
    let Some(lake) = config.lake.as_ref() else {
        return Err(
            "events-copy needs ESCUREL_INDEX_BACKEND=ducklake and the ESCUREL_DUCKLAKE_* settings"
                .into(),
        );
    };
    if !lake.is_pg_catalog() {
        return Err(
            "events-copy needs a Postgres catalog: the source tables live in the catalog's database".into(),
        );
    }
    config.ensure_data_dir()?;
    let _lease = if apply {
        match escurel_index::snapshot::WriterLease::acquire(&lake.catalog_dsn).await {
            Ok(Some(lease)) => Some(lease),
            Ok(None) => {
                return Err("events-copy: a writer holds the single-writer lease on this catalog; stop it first".into());
            }
            Err(e) => return Err(format!("events-copy: catalog unreachable: {e}").into()),
        }
    } else {
        None
    };
    let report = escurel_index::snapshot::events_copy(
        lake,
        &EventsCopyOptions {
            source_dsn: &lake.catalog_dsn,
            tenant: &config.tenant,
            apply,
            tables: &tables,
        },
    )
    .await?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

/// `escurel-server lake-upgrade [--dry-run]`: re-pin the DuckLake manifest to this build's schema
/// version when (and only when) the lake is one declared-compatible version behind
/// (`Migrator::LAKE_ADOPTS_FROM`). Configured through the same `ESCUREL_DUCKLAKE_*` environment as the
/// server; prints the report as JSON on stdout; exits non-zero for an unknown jump or a newer lake.
///
/// `--to N` is the REVERSE, for a declared-compatible older version only (a failed cutover must not strand the
/// previous release, which refuses a lake pinned at this build's version): it walks the pin back to `N`,
/// idempotently, and refuses anything else.
///
/// Stopped-writer semantics: on a Postgres catalog it takes the single-writer lease for the duration
/// and refuses while a writer holds it, so it can never race a live publish (which would re-pin the
/// manifest wholesale anyway).
async fn cmd_lake_upgrade(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut dry_run = false;
    let mut to: Option<u32> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dry-run" => dry_run = true,
            "--to" => {
                let v = it
                    .next()
                    .ok_or("lake-upgrade: --to needs a schema version")?;
                to = Some(v.parse().map_err(|_| {
                    format!("lake-upgrade: --to needs a non-negative schema version, got `{v}`")
                })?);
            }
            other => {
                return Err(format!(
                    "lake-upgrade: unknown argument `{other}` (only --dry-run and --to N)"
                )
                .into());
            }
        }
    }
    let config = EscurelConfig::from_env()?;
    let Some(lake) = config.lake.as_ref() else {
        return Err(
            "lake-upgrade needs ESCUREL_INDEX_BACKEND=ducklake and the ESCUREL_DUCKLAKE_* settings"
                .into(),
        );
    };
    // First step of the migration job on a FRESH volume: nothing has created the data dir / DuckDB home yet.
    config.ensure_data_dir()?;
    let _lease = if lake.is_pg_catalog() && !dry_run {
        match escurel_index::snapshot::WriterLease::acquire(&lake.catalog_dsn).await {
            Ok(Some(lease)) => Some(lease),
            Ok(None) => {
                return Err("lake-upgrade: a writer holds the single-writer lease on this catalog; stop it first".into());
            }
            Err(e) => return Err(format!("lake-upgrade: catalog unreachable: {e}").into()),
        }
    } else {
        None
    };
    // `--to` this build's own version is the plain upgrade; any other target is the reverse for a
    // declared-compatible older version (a failed cutover must not strand the previous release).
    let report = match to {
        Some(n) if n != escurel_index::Migrator::SCHEMA_VERSION => {
            escurel_index::snapshot::lake_downgrade(lake, n, dry_run).await?
        }
        _ => escurel_index::snapshot::lake_upgrade(lake, dry_run).await?,
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
