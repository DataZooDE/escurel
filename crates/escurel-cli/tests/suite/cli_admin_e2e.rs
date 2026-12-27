//! End-to-end tests for the `escurel admin` command group.
//!
//! Real gateway via `escurel-test-support` with a real tempdir-backed
//! `FsTenantStore` + quota wired, driven through the compiled binary.
//! Covers the unary admin commands and the streaming ones (rebuild,
//! tenant export/import).

use std::path::PathBuf;
use std::sync::Arc;

use assert_cmd::Command;
use escurel_admin::{FsTenantStore, TenantSpec, TenantStore};
use escurel_quota::{QuotaConfig, QuotaManager};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::Value;
use tempfile::TempDir;

const TENANT: &str = "acme";
// `promotable: true` lets the same fixture drive the pack-export AND
// the promotion-harvest e2e (a curator-marked, firm-authored skill).
const CUSTOMER_SKILL: &str =
    "---\nkind: skill\nid: customer\ndescription: x\npromotable: true\n---\n# customer\n";

struct Harness {
    process: EscurelProcess,
    http_addr: String,
    admin_token: String,
    operator_token: String,
    agent_token: String,
    tenants_root: PathBuf,
    _tenants_dir: TempDir,
}

async fn start() -> Harness {
    let tenants_dir = TempDir::new().unwrap();
    let tenants_root = tenants_dir.path().to_path_buf();
    let tenant_store: Arc<dyn TenantStore> = Arc::new(FsTenantStore::new(tenants_root.clone()));
    // Provision the JWT tenant in the FsTenantStore so the export RPC
    // (which walks `<root>/<tenant>/markdown`) has a directory to tar,
    // and mirror a markdown page into it so the tarball is non-trivial.
    tenant_store
        .create(&TenantSpec {
            tenant_id: TENANT.to_owned(),
            display_name: "Acme".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    let md = tenants_root.join(TENANT).join("markdown").join("skills");
    std::fs::create_dir_all(&md).unwrap();
    std::fs::write(md.join("customer.md"), CUSTOMER_SKILL).unwrap();
    let quota = Arc::new(QuotaManager::new(QuotaConfig {
        queries_per_minute: 100,
        writes_per_minute: 50,
        embeds_per_minute: 25,
        concurrent_sessions: 4,
        max_blob_bytes: 25 * 1024 * 1024,
    }));
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("customer", CUSTOMER_SKILL)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            gateway_version: Some("1.0.0-test".to_owned()),
            tenant_store: Some(tenant_store),
            quota: Some(quota),
            // Enables the pack surface (`admin pack export`); harmless
            // for every other test in this file.
            pack_secret: Some("cli-pack-secret".to_owned()),
            ..Default::default()
        },
    })
    .await;
    let http_addr = process
        .base_url()
        .strip_prefix("http://")
        .unwrap()
        .to_owned();
    Harness {
        admin_token: process.mint_token(TENANT, Role::Admin),
        operator_token: process.mint_operator_token(TENANT),
        agent_token: process.mint_token(TENANT, Role::Agent),
        process,
        http_addr,
        tenants_root,
        _tenants_dir: tenants_dir,
    }
}

fn v(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

async fn admin(h: &Harness, args: Vec<String>) -> std::process::Output {
    run_as(h, h.admin_token.clone(), args).await
}

/// The tenant registry (`admin tenant ...`) is the operator's: it needs an operator credential.
async fn operator(h: &Harness, args: Vec<String>) -> std::process::Output {
    run_as(h, h.operator_token.clone(), args).await
}

async fn run_as(h: &Harness, token: String, args: Vec<String>) -> std::process::Output {
    let addr = h.http_addr.clone();
    tokio::task::spawn_blocking(move || {
        Command::cargo_bin("escurel")
            .unwrap()
            .env("ESCUREL_SERVER", format!("http://{addr}"))
            .env("ESCUREL_TOKEN", token)
            .args(&args)
            .assert()
            .success()
            .get_output()
            .clone()
    })
    .await
    .unwrap()
}

fn json(out: &std::process::Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("stdout is JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_health_reports_version() {
    let h = start().await;
    let out = admin(&h, v(&["admin", "health"])).await;
    assert_eq!(json(&out)["version"], "1.0.0-test");
    h.process.shutdown().await;
}

/// Tenant lifecycle through the CLI: create → get → list → update →
/// delete, with on-disk provisioning verified.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_tenant_crud_lifecycle() {
    let h = start().await;
    let created = operator(
        &h,
        v(&[
            "admin",
            "tenant",
            "create",
            "--id",
            "globex",
            "--name",
            "Globex Corp",
        ]),
    )
    .await;
    assert_eq!(json(&created)["tenant"]["tenant_id"], "globex");
    assert!(h.tenants_root.join("globex").join("tenant.json").is_file());

    let got = operator(&h, v(&["admin", "tenant", "get", "--id", "globex"])).await;
    assert_eq!(json(&got)["tenant"]["display_name"], "Globex Corp");

    let listed = operator(&h, v(&["admin", "tenant", "list"])).await;
    assert!(
        json(&listed)["tenants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["tenant_id"] == "globex")
    );

    let updated = operator(
        &h,
        v(&[
            "admin", "tenant", "update", "--id", "globex", "--name", "Renamed",
        ]),
    )
    .await;
    assert_eq!(json(&updated)["tenant"]["display_name"], "Renamed");

    // #827: a per-tenant transcript retention, kept across a later partial update.
    let retention = operator(
        &h,
        v(&[
            "admin",
            "tenant",
            "update",
            "--id",
            "globex",
            "--transcript-retention-days",
            "7",
        ]),
    )
    .await;
    assert_eq!(json(&retention)["tenant"]["transcript_retention_days"], 7);
    let renamed = operator(
        &h,
        v(&[
            "admin", "tenant", "update", "--id", "globex", "--name", "Again",
        ]),
    )
    .await;
    assert_eq!(json(&renamed)["tenant"]["transcript_retention_days"], 7);
    let cleared = operator(
        &h,
        v(&[
            "admin",
            "tenant",
            "update",
            "--id",
            "globex",
            "--clear-transcript-retention",
        ]),
    )
    .await;
    assert!(
        json(&cleared)["tenant"]["transcript_retention_days"].is_null(),
        "back to the gateway's retention: {}",
        json(&cleared)
    );

    let deleted = operator(&h, v(&["admin", "tenant", "delete", "--id", "globex"])).await;
    assert_eq!(json(&deleted)["deleted"], true);
    assert!(!h.tenants_root.join("globex").exists());
    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_audit_and_quota() {
    let h = start().await;
    let audit = admin(&h, v(&["admin", "audit", "--tenant", TENANT])).await;
    let a = json(&audit);
    assert!(a["markdown_not_in_duckdb"].as_array().unwrap().is_empty());

    let quota = admin(&h, v(&["admin", "quota", "--tenant", TENANT])).await;
    assert_eq!(json(&quota)["queries_remaining"], 100);
    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_rebuild_reports_terminal_progress() {
    let h = start().await;
    // The MCP transport is one-shot: rebuild returns the terminal
    // `{done, total}` rather than a stream of progress chunks.
    let out = admin(&h, v(&["admin", "rebuild", "--tenant", TENANT])).await;
    let prog = json(&out);
    assert_eq!(prog["done"], prog["total"], "rebuild done == total: {prog}");
    h.process.shutdown().await;
}

/// `rebuild` takes `--timeout-secs` like `migrate-kind` (a big tenant takes minutes, and the old fixed
/// 60 s client deadline gave up mid-rebuild); the server keeps rebuilding when a client gives up.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_rebuild_accepts_a_timeout_flag() {
    let h = start().await;
    let out = admin(
        &h,
        v(&[
            "admin",
            "rebuild",
            "--tenant",
            TENANT,
            "--timeout-secs",
            "120",
        ]),
    )
    .await;
    let prog = json(&out);
    assert_eq!(prog["done"], prog["total"], "rebuild done == total: {prog}");
    h.process.shutdown().await;
}

/// Export a tenant to a file, then import it back into the same tenant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_tenant_export_then_import() {
    let h = start().await;
    let tar = h.tenants_root.join("acme.tgz");
    let tar_str = tar.to_str().unwrap().to_owned();

    let exp = admin(
        &h,
        v(&[
            "admin", "tenant", "export", "--id", TENANT, "--out", &tar_str,
        ]),
    )
    .await;
    assert!(json(&exp)["bytes_exported"].as_u64().unwrap() > 0);
    assert!(tar.is_file());

    // Restore into the credential's own tenant: a tenant admin cannot import into another one.
    let imp = admin(
        &h,
        v(&[
            "admin", "tenant", "import", "--id", TENANT, "--in", &tar_str,
        ]),
    )
    .await;
    assert!(json(&imp)["bytes_imported"].as_u64().unwrap() > 0);
    h.process.shutdown().await;
}

/// Build a signed skill pack through the CLI: the tarball and its
/// `pack.manifest.json` land on disk, and the manifest carries the
/// pinned identity + content hash.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_pack_export_writes_tarball_and_manifest() {
    let h = start().await;
    let out = h.tenants_root.join("crm-core.pack.tgz");
    let out_str = out.to_str().unwrap().to_owned();

    let exp = admin(
        &h,
        v(&[
            "admin",
            "pack",
            "export",
            "--tenant",
            TENANT,
            "--id",
            "crm-core",
            "--version",
            "1",
            "--vertical",
            "crm",
            "--publisher",
            "hub.test",
            "--skill",
            "customer",
            "--out",
            &out_str,
        ]),
    )
    .await;
    let r = json(&exp);
    assert_eq!(r["pack"], "crm-core@v1");
    assert!(r["bytes_exported"].as_u64().unwrap() > 0);
    assert!(out.is_file(), "pack tarball written");

    let manifest_path = h.tenants_root.join("crm-core.pack.tgz.manifest.json");
    assert!(manifest_path.is_file(), "manifest written next to the pack");
    let manifest: Value = serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    assert_eq!(manifest["id"], "crm-core");
    assert_eq!(manifest["version"], 1);
    assert_eq!(manifest["vertical"], "crm");
    assert!(
        manifest["signature"]
            .as_str()
            .unwrap()
            .starts_with("sha256="),
        "{manifest}"
    );

    // Offline-tarball import (the air-gapped transport): the two files
    // written above are all a SPOKE needs — a separate gateway with its
    // own empty corpus (importing back into the exporting tenant would
    // correctly refuse with pack_skill_collision: the tenant's own
    // `customer` skill page already declares the id).
    let spoke = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        config_overrides: ConfigOverrides {
            pack_secret: Some("cli-pack-secret".to_owned()),
            ..Default::default()
        },
    })
    .await;
    let spoke_addr = spoke.base_url().strip_prefix("http://").unwrap().to_owned();
    let spoke_token = spoke.mint_token(TENANT, Role::Admin);
    let spoke_admin = |args: Vec<String>| {
        let addr = spoke_addr.clone();
        let token = spoke_token.clone();
        tokio::task::spawn_blocking(move || {
            Command::cargo_bin("escurel")
                .unwrap()
                .env("ESCUREL_SERVER", format!("http://{addr}"))
                .env("ESCUREL_TOKEN", token)
                .args(&args)
                .assert()
                .success()
                .get_output()
                .clone()
        })
    };
    // The manifest path defaults to `<in>.manifest.json`, so only
    // `--in` is passed.
    let imp = spoke_admin(v(&[
        "admin", "pack", "import", "--tenant", TENANT, "--in", &out_str,
    ]))
    .await
    .unwrap();
    let r = json(&imp);
    assert_eq!(r["pack"], "crm-core");
    assert_eq!(r["pages_imported"], 1);
    assert_eq!(r["layer"], "base@crm-core@v1");

    // And the pin is visible on the spoke — with the full subscription
    // row (identity, provenance, integrity), not just id + version.
    let listed = spoke_admin(v(&["admin", "pack", "list", "--tenant", TENANT]))
        .await
        .unwrap();
    let packs = json(&listed)["packs"].as_array().unwrap().clone();
    assert_eq!(packs.len(), 1, "{listed:?}");
    assert_eq!(packs[0]["pack_id"], "crm-core");
    assert_eq!(packs[0]["version"], 1);
    assert_eq!(packs[0]["vertical"], "crm", "{packs:?}");
    assert_eq!(packs[0]["publisher"], "hub.test", "{packs:?}");
    assert!(
        packs[0]["content_hash"]
            .as_str()
            .is_some_and(|h| h.starts_with("sha256:")),
        "{packs:?}"
    );

    // Unsubscribe drops pages + pin (agy review: exercise the actual
    // CLI command, not only the parity mapping).
    let un = spoke_admin(v(&[
        "admin",
        "pack",
        "unsubscribe",
        "--tenant",
        TENANT,
        "--id",
        "crm-core",
    ]))
    .await
    .unwrap();
    assert_eq!(json(&un)["pages_removed"], 1, "{un:?}");
    let listed = spoke_admin(v(&["admin", "pack", "list", "--tenant", TENANT]))
        .await
        .unwrap();
    assert!(json(&listed)["packs"].as_array().unwrap().is_empty());

    spoke.shutdown().await;
    h.process.shutdown().await;
}

/// The pack UPGRADE path end to end through the CLI: export v1 on the
/// hub → import into a spoke → export v2 → `pack rebase --dry-run`
/// (plan only, pin stays) → real `pack rebase` (pin moves), observed
/// via `pack list` on the spoke.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_pack_rebase_moves_the_pin_on_a_spoke() {
    let h = start().await;
    let export = |version: &'static str, out: String| {
        let args = v(&[
            "admin",
            "pack",
            "export",
            "--tenant",
            TENANT,
            "--id",
            "crm-core",
            "--version",
            version,
            "--vertical",
            "crm",
            "--publisher",
            "hub.test",
            "--skill",
            "customer",
            "--out",
            &out,
        ]);
        admin(&h, args)
    };
    let v1 = h.tenants_root.join("crm-core.v1.tgz");
    let v2 = h.tenants_root.join("crm-core.v2.tgz");
    let v1_str = v1.to_str().unwrap().to_owned();
    let v2_str = v2.to_str().unwrap().to_owned();
    export("1", v1_str.clone()).await;
    export("2", v2_str.clone()).await;

    // A spoke with its own empty corpus subscribes at v1.
    let spoke = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        config_overrides: ConfigOverrides {
            pack_secret: Some("cli-pack-secret".to_owned()),
            ..Default::default()
        },
    })
    .await;
    let spoke_addr = spoke.base_url().strip_prefix("http://").unwrap().to_owned();
    let spoke_token = spoke.mint_token(TENANT, Role::Admin);
    let spoke_admin = |args: Vec<String>| {
        let addr = spoke_addr.clone();
        let token = spoke_token.clone();
        tokio::task::spawn_blocking(move || {
            Command::cargo_bin("escurel")
                .unwrap()
                .env("ESCUREL_SERVER", format!("http://{addr}"))
                .env("ESCUREL_TOKEN", token)
                .args(&args)
                .assert()
                .success()
                .get_output()
                .clone()
        })
    };
    spoke_admin(v(&[
        "admin", "pack", "import", "--tenant", TENANT, "--in", &v1_str,
    ]))
    .await
    .unwrap();

    // Dry-run first: the plan comes back, the pin does not move.
    let dry = spoke_admin(v(&[
        "admin",
        "pack",
        "rebase",
        "--tenant",
        TENANT,
        "--in",
        &v2_str,
        "--dry-run",
    ]))
    .await
    .unwrap();
    let r = json(&dry);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["dry_run"], true, "{r}");
    assert_eq!(r["would_import"], 1, "{r}");
    assert_eq!(r["would_remove"], 0, "{r}");
    assert_eq!(r["from_version"], 1, "{r}");
    assert_eq!(r["to_version"], 2, "{r}");
    let listed = spoke_admin(v(&["admin", "pack", "list", "--tenant", TENANT]))
        .await
        .unwrap();
    assert_eq!(
        json(&listed)["packs"][0]["version"],
        1,
        "dry-run must not move the pin: {listed:?}"
    );

    // Real rebase: the pin moves to v2.
    let reb = spoke_admin(v(&[
        "admin", "pack", "rebase", "--tenant", TENANT, "--in", &v2_str,
    ]))
    .await
    .unwrap();
    let r = json(&reb);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["to_version"], 2, "{r}");
    let listed = spoke_admin(v(&["admin", "pack", "list", "--tenant", TENANT]))
        .await
        .unwrap();
    let packs = json(&listed)["packs"].as_array().unwrap().clone();
    assert_eq!(packs.len(), 1, "{listed:?}");
    assert_eq!(packs[0]["pack_id"], "crm-core");
    assert_eq!(packs[0]["version"], 2, "the pin moved: {packs:?}");

    spoke.shutdown().await;
    h.process.shutdown().await;
}

/// `pack list --tenant` is kept for symmetry with the other pack
/// commands, but the gateway is single-tenant — its help text must say
/// so instead of implying cross-tenant reach.
#[test]
fn pack_list_help_documents_the_single_tenant_gateway() {
    let out = Command::cargo_bin("escurel")
        .unwrap()
        .args(["admin", "pack", "list", "--help"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(
        help.contains("single-tenant"),
        "--tenant help must note the single-tenant gateway:\n{help}"
    );
}

/// `pack verify` is purely LOCAL: it checks the manifest HMAC + the
/// tarball content hash with `ESCUREL_PACK_SECRET` from the environment
/// and never talks to a server — the receiving side of the air-gapped
/// transport, before anything is imported.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_pack_verify_is_local_and_fail_closed() {
    let h = start().await;
    let out = h.tenants_root.join("verify-me.pack.tgz");
    let out_str = out.to_str().unwrap().to_owned();
    admin(
        &h,
        v(&[
            "admin",
            "pack",
            "export",
            "--tenant",
            TENANT,
            "--id",
            "crm-core",
            "--version",
            "1",
            "--vertical",
            "crm",
            "--publisher",
            "hub.test",
            "--skill",
            "customer",
            "--out",
            &out_str,
        ]),
    )
    .await;

    // Local verify: no server, no client — GARBAGE in ESCUREL_SERVER
    // (no scheme, would fail client construction) and a token that is
    // not a legal HTTP header value prove the command never builds a
    // transport, let alone dials one.
    let verify = |input: String, secret: Option<&'static str>| {
        tokio::task::spawn_blocking(move || {
            let mut cmd = Command::cargo_bin("escurel").unwrap();
            cmd.env("ESCUREL_SERVER", "not-a-url")
                .env("ESCUREL_TOKEN", "not\na-header-value")
                .env_remove("ESCUREL_PACK_SECRET")
                .args(["admin", "pack", "verify", "--in", &input]);
            if let Some(s) = secret {
                cmd.env("ESCUREL_PACK_SECRET", s);
            }
            cmd.output().unwrap()
        })
    };

    // Authentic pack + right secret ⇒ ok, with the pinned identity.
    let ok = verify(out_str.clone(), Some("cli-pack-secret"))
        .await
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let r = json(&ok);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["pack"], "crm-core");
    assert_eq!(r["version"], 1);
    assert!(
        r["content_hash"].as_str().unwrap().starts_with("sha256:"),
        "{r}"
    );

    // One flipped byte in the tarball ⇒ pack_signature_invalid.
    let corrupt = h.tenants_root.join("corrupt.pack.tgz");
    let mut bytes = std::fs::read(&out).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0x01;
    std::fs::write(&corrupt, &bytes).unwrap();
    std::fs::copy(
        h.tenants_root.join("verify-me.pack.tgz.manifest.json"),
        h.tenants_root.join("corrupt.pack.tgz.manifest.json"),
    )
    .unwrap();
    let bad = verify(
        corrupt.to_str().unwrap().to_owned(),
        Some("cli-pack-secret"),
    )
    .await
    .unwrap();
    assert!(
        !bad.status.success(),
        "tampered pack must fail verification"
    );
    let err: Value = serde_json::from_slice(&bad.stderr).expect("stderr is JSON");
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("pack_signature_invalid"),
        "got: {err}"
    );

    // No ESCUREL_PACK_SECRET ⇒ a clear, actionable error.
    let unset = verify(out_str.clone(), None).await.unwrap();
    assert!(!unset.status.success());
    let err: Value = serde_json::from_slice(&unset.stderr).expect("stderr is JSON");
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("ESCUREL_PACK_SECRET"),
        "got: {err}"
    );

    h.process.shutdown().await;
}

/// Harvest a promotion candidate through the CLI: the curator-marked
/// skill leaves as a signed candidate bundle + manifest, and the
/// server's audit event id comes back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_pack_submit_promotion_writes_candidate_files() {
    let h = start().await;
    let out = h.tenants_root.join("crm-harvest.pack.tgz");
    let out_str = out.to_str().unwrap().to_owned();

    let sub = admin(
        &h,
        v(&[
            "admin",
            "pack",
            "submit-promotion",
            "--tenant",
            TENANT,
            "--id",
            "crm-harvest",
            "--vertical",
            "crm",
            "--skill",
            "customer",
            "--out",
            &out_str,
        ]),
    )
    .await;
    let r = json(&sub);
    assert_eq!(r["candidate"], "crm-harvest");
    assert!(r["bytes_exported"].as_u64().unwrap() > 0);
    assert!(
        r["event_id"].as_str().is_some_and(|s| !s.is_empty()),
        "audit event id returned: {r}"
    );
    assert!(out.is_file());
    assert!(
        h.tenants_root
            .join("crm-harvest.pack.tgz.manifest.json")
            .is_file()
    );

    // Back-compat: `--candidate-id` stays as a hidden alias of `--id`
    // (scripts written against the original flag keep working).
    let alias_out = h.tenants_root.join("crm-harvest-2.pack.tgz");
    let alias_out_str = alias_out.to_str().unwrap().to_owned();
    let sub = admin(
        &h,
        v(&[
            "admin",
            "pack",
            "submit-promotion",
            "--tenant",
            TENANT,
            "--candidate-id",
            "crm-harvest-2",
            "--vertical",
            "crm",
            "--skill",
            "customer",
            "--out",
            &alias_out_str,
        ]),
    )
    .await;
    assert_eq!(json(&sub)["candidate"], "crm-harvest-2");
    assert!(alias_out.is_file());

    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_rejects_agent_token() {
    let h = start().await;
    let addr = h.http_addr.clone();
    let token = h.agent_token.clone();
    let out = tokio::task::spawn_blocking(move || {
        Command::cargo_bin("escurel")
            .unwrap()
            .env("ESCUREL_SERVER", format!("http://{addr}"))
            .env("ESCUREL_TOKEN", token)
            .args(["admin", "tenant", "list"])
            .assert()
            .failure()
            .get_output()
            .clone()
    })
    .await
    .unwrap();
    let err: Value = serde_json::from_slice(&out.stderr).expect("stderr is JSON");
    // The admin tools live on the same `/mcp` endpoint; an agent-role
    // token reaches the dispatcher and gets the JSON-RPC `-32001`
    // ("admin role required for this tool") error, surfaced verbatim.
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("admin role"),
        "got: {err}"
    );
    h.process.shutdown().await;
}

/// #821: `run usage` rolls a filed `run-finished` up, and `event list
/// --since/--until` windows the run label — both through the binary.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_usage_and_a_windowed_event_list() {
    let h = start().await;
    for (run, at, cost) in [
        ("r1", "2026-10-01T09:00:00Z", "0.25"),
        ("r2", "2026-09-01T09:00:00Z", "4.0"),
    ] {
        let body = format!(
            r#"{{"status":"processed","usage":{{"input_tokens":7,"output_tokens":3,"cost_usd":{cost},"model":"m"}}}}"#
        );
        let provenance = format!(r#"{{"runner":{{"run_id":"{run}","skill":"customer"}}}}"#);
        admin(
            &h,
            v(&[
                "event",
                "capture",
                "--source",
                "escurel-runner",
                "--mime",
                "application/json",
                "--label-skill",
                "escurel:run",
                "--title",
                "run-finished",
                "--kind",
                "system",
                "--event-id",
                &format!("run:{run}:finished"),
                "--at",
                at,
                "--body",
                &body,
                "--provenance",
                &provenance,
            ]),
        )
        .await;
    }
    let window = [
        "--since",
        "2026-10-01T00:00:00Z",
        "--until",
        "2026-11-01T00:00:00Z",
    ];

    let mut args = v(&["run", "usage", "--group-by", "skill,model"]);
    args.extend(v(&window));
    let report = json(&admin(&h, args).await);
    assert_eq!(
        report["rows"],
        serde_json::json!([{ "group": { "skill": "customer", "model": "m" }, "runs": 1,
            "by_status": { "processed": 1 }, "input_tokens": 7, "output_tokens": 3,
            "cost_usd": 0.25, "priced_runs": 1, "unpriced_runs": 0 }]),
        "{report}"
    );
    assert_eq!(report["total"]["runs"], 1, "{report}");

    let mut args = v(&["event", "list", "--label", "escurel:run"]);
    args.extend(v(&window));
    let listed = json(&admin(&h, args).await);
    let ids: Vec<&str> = listed["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["run:r1:finished"], "{listed}");
    h.process.shutdown().await;
}

#[test]
fn tenant_update_rejects_unknown_status() {
    // Rejected while parsing: no gateway is ever contacted.
    let out = Command::cargo_bin("escurel")
        .unwrap()
        .env("ESCUREL_SERVER", "http://127.0.0.1:1")
        .args([
            "admin", "tenant", "update", "--id", "acme", "--status", "suspend",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("active") && err.contains("suspended"),
        "must list the valid values: {err}"
    );
}
