//! Real end-to-end integration tests for Phase 4A CLI backup, restore, and
//! `escurel mirror login` commands.
//!
//! Exercises the real `escurel` and `escurel-server` binaries with realistic
//! German + English pages and uploaded documents:
//! - `escurel backup --keep 2` (run 3 times, verify pruning to 2 archives,
//!   inspect tar entries proving NO `.duckdb`, `.wal`, `server.lock`, or `token`)
//! - wipe workspace -> `escurel restore` -> `escurel up` -> `escurel search`
//! - `escurel restore` rejects path traversal (`../`), absolute paths, and symlinks
//! - `escurel mirror login onedrive|gdrive` writes peer sync config cleanly

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::Value;
use tar::Archive;
use tempfile::TempDir;

fn escurel_bin() -> PathBuf {
    assert_cmd::cargo::cargo_bin("escurel")
}

fn escurel_server_bin() -> PathBuf {
    if let Ok(p) = std::env::var("ESCUREL_SERVER_BIN")
        && !p.is_empty()
    {
        return PathBuf::from(p);
    }
    let cli = escurel_bin();
    let dir = cli.parent().expect("escurel binary parent dir");
    let exe_name = if cfg!(windows) {
        "escurel-server.exe"
    } else {
        "escurel-server"
    };
    let candidate = dir.join(exe_name);
    if candidate.exists() {
        return candidate;
    }
    if let Some(parent) = dir.parent() {
        let up = parent.join(exe_name);
        if up.exists() {
            return up;
        }
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.join("../..");
    let status = Command::new(env!("CARGO"))
        .args(["build", "-p", "escurel-server", "--bin", "escurel-server"])
        .current_dir(&workspace_root)
        .status()
        .expect("build escurel-server");
    assert!(status.success(), "cargo build -p escurel-server failed");
    if candidate.exists() {
        return candidate;
    }
    dir.parent()
        .map(|p| p.join(exe_name))
        .filter(|p| p.exists())
        .expect("escurel-server binary after cargo build")
}

struct IsolatedCli {
    _root: TempDir,
    config_home: PathBuf,
    data_home: PathBuf,
    server_bin: PathBuf,
}

impl IsolatedCli {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let config_home = root.path().join("xdg-config");
        let data_home = root.path().join("xdg-data");
        std::fs::create_dir_all(&config_home).unwrap();
        std::fs::create_dir_all(&data_home).unwrap();
        let server_bin = escurel_server_bin();
        Self {
            _root: root,
            config_home,
            data_home,
            server_bin,
        }
    }

    fn cmd(&self, args: &[&str]) -> std::process::Output {
        Command::new(escurel_bin())
            .args(args)
            .env("HOME", self._root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("ESCUREL_SERVER_BIN", &self.server_bin)
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .output()
            .expect("run escurel CLI")
    }

    fn run_json(&self, args: &[&str]) -> Value {
        let out = self.cmd(args);
        assert!(
            out.status.success(),
            "escurel {:?} failed (status={:?}):\nstdout: {}\nstderr: {}",
            args,
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "invalid JSON stdout from escurel {:?}: {e}\nstdout: {}",
                args,
                String::from_utf8_lossy(&out.stdout)
            )
        })
    }

    fn run_with_stdin(&self, args: &[&str], stdin_body: &str) -> Value {
        let mut child = Command::new(escurel_bin())
            .args(args)
            .env("HOME", self._root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("ESCUREL_SERVER_BIN", &self.server_bin)
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn escurel CLI");
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(stdin_body.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "escurel {:?} failed:\nstdout: {}\nstderr: {}",
            args,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn config_path(&self) -> PathBuf {
        self.config_home.join("escurel").join("config.toml")
    }

    fn workspace_dir(&self, name: &str) -> PathBuf {
        self.data_home.join("escurel").join("workspaces").join(name)
    }
}

fn list_tar_gz_entries(archive_path: &Path) -> BTreeSet<String> {
    let f = std::fs::File::open(archive_path).expect("open tar.gz");
    let dec = GzDecoder::new(f);
    let mut tar = Archive::new(dec);
    tar.entries()
        .expect("read tar entries")
        .map(|e| {
            e.expect("tar entry")
                .path()
                .expect("tar entry path")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn backup_excludes_duckdb_and_tokens_prunes_keep_and_restore_rebuilds_searchable_corpus() {
    let cli = IsolatedCli::new();
    let backup_dir = cli._root.path().join("my-backups");

    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    cli.run_json(&["up"]);

    // Seed note + document skills, realistic German + English pages, and an uploaded document.
    cli.run_with_stdin(
        &[
            "--workspace",
            "personal",
            "page",
            "update",
            "markdown/skills/note.md",
        ],
        "---\nkind: skill\nid: note\ndescription: Note.\nrequired_frontmatter: [id, title]\n---\n# note\n",
    );
    cli.run_with_stdin(
        &[
            "--workspace",
            "personal",
            "page",
            "update",
            "markdown/skills/document.md",
        ],
        "---\nkind: skill\nid: document\ndescription: Uploaded document.\nrequired_frontmatter: [id, title]\nbackend:\n  kind: document\n  accepts:\n    - text/plain\n---\n# document\n",
    );
    cli.run_with_stdin(
        &[
            "--workspace",
            "personal",
            "page",
            "update",
            "markdown/instances/note/buergeramt-termin.md",
        ],
        "---\nkind: instance\nskill: note\nid: buergeramt-termin\ntitle: Bürgeramt Termin & Reisepass\n---\n# Bürgeramt Termin\n\nPersonalausweis und Reisepass rechtzeitig im Rathaus Mitte verlängern.\n",
    );
    cli.run_with_stdin(
        &[
            "--workspace",
            "personal",
            "page",
            "update",
            "markdown/instances/note/engineering-onboarding.md",
        ],
        "---\nkind: instance\nskill: note\nid: engineering-onboarding\ntitle: Engineering Onboarding Guide\n---\n# Onboarding\n\nConfigure DuckDB workspace isolation and review architecture decision records.\n",
    );

    let receipt_path = cli._root.path().join("steuerbeleg-2026.txt");
    std::fs::write(
        &receipt_path,
        "Steuerbeleg 2026: Fachliteratur und Arbeitsmittel Quittung.\n",
    )
    .unwrap();
    cli.run_json(&[
        "--workspace",
        "personal",
        "ingest",
        receipt_path.to_str().unwrap(),
        "--title",
        "Steuerbeleg 2026",
    ]);

    cli.run_json(&["down"]);

    // Verify derived DuckDB and secret token exist on disk before backing up.
    assert!(
        cli.workspace_dir("personal")
            .join("escurel.duckdb")
            .exists()
    );
    assert!(cli.data_home.join("escurel").join("token").exists());

    // Run `escurel backup --keep 2` THREE times -> verify pruning keeps only 2 archives.
    let mut created_archives = Vec::new();
    for _ in 0..3 {
        let out = cli.run_json(&[
            "backup",
            "--workspace",
            "personal",
            "--out",
            backup_dir.to_str().unwrap(),
            "--keep",
            "2",
        ]);
        created_archives.push(PathBuf::from(
            out["archive"].as_str().expect("archive path"),
        ));
    }

    let remaining: Vec<PathBuf> = std::fs::read_dir(&backup_dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".tar.gz"))
        })
        .collect();
    assert_eq!(
        remaining.len(),
        2,
        "expected `--keep 2` to prune 3 backups down to 2, got: {remaining:?}"
    );
    assert!(
        !created_archives[0].exists(),
        "oldest backup should have been pruned"
    );
    let latest_archive = &created_archives[2];
    assert!(latest_archive.exists());

    // Inspect tar entries: must include config.toml + markdown/ + blobs/, NEVER .duckdb/.wal/server.lock/token!
    let entries = list_tar_gz_entries(latest_archive);
    assert!(
        entries.iter().any(|e| e == "config.toml"),
        "backup must include config.toml: {entries:?}"
    );
    assert!(
        entries
            .iter()
            .any(|e| e == "markdown/instances/note/buergeramt-termin.md"),
        "backup must include canonical German markdown page: {entries:?}"
    );
    assert!(
        entries.iter().any(|e| e.starts_with("blobs/")),
        "backup must include canonical blobs/: {entries:?}"
    );
    for entry in &entries {
        assert!(
            !entry.contains(".duckdb")
                && !entry.ends_with(".wal")
                && !entry.ends_with("server.lock")
                && !entry.ends_with("token")
                && !entry.contains("oauth"),
            "backup archive MUST NOT contain derived DB or secrets, found: {entry}"
        );
    }

    // Wipe the workspace completely (both OS app-data runtime dir and visible canonical dir) and restore from the archive!
    let ws_dir = cli.workspace_dir("personal");
    let visible_dir = cli._root.path().join("Escurel").join("personal");
    std::fs::remove_dir_all(&ws_dir).unwrap();
    if visible_dir.exists() {
        std::fs::remove_dir_all(&visible_dir).unwrap();
    }
    assert!(!ws_dir.exists());
    assert!(!visible_dir.exists());

    let restore_out = cli.run_json(&[
        "restore",
        latest_archive.to_str().unwrap(),
        "--workspace",
        "personal",
    ]);
    assert_eq!(restore_out["status"], "restored");
    assert!(
        restore_out["next_steps"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "restore output should include next_steps: {restore_out}"
    );

    // Restoring again over non-empty workspace without `--force` must refuse.
    let no_force = cli.cmd(&[
        "restore",
        latest_archive.to_str().unwrap(),
        "--workspace",
        "personal",
    ]);
    assert!(
        !no_force.status.success(),
        "restore over existing workspace without --force must fail"
    );

    // Plant a stale `escurel.duckdb` and run `restore --force` -> must drop stale DuckDB.
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(ws_dir.join("escurel.duckdb"), b"STALE-DUCKDB").unwrap();
    cli.run_json(&[
        "restore",
        latest_archive.to_str().unwrap(),
        "--workspace",
        "personal",
        "--force",
    ]);
    assert!(
        !ws_dir.join("escurel.duckdb").exists(),
        "restore must drop stale derived escurel.duckdb so next boot rebuilds cleanly"
    );

    // Boot `escurel up` and verify `escurel search` finds restored German + English pages + blob doc!
    cli.run_json(&["up"]);

    let mut found_de = false;
    for _ in 0..30 {
        let res = cli.run_json(&[
            "--workspace",
            "personal",
            "search",
            "Bürgeramt Reisepass",
            "--k",
            "10",
        ]);
        if res["hits"].as_array().is_some_and(|hits| {
            hits.iter().any(|h| {
                h["page_id"].as_str() == Some("markdown/instances/note/buergeramt-termin.md")
            })
        }) {
            found_de = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    assert!(
        found_de,
        "restored German page must be searchable after escurel up"
    );

    let res_en = cli.run_json(&[
        "--workspace",
        "personal",
        "search",
        "DuckDB workspace isolation",
        "--k",
        "10",
    ]);
    assert!(
        res_en["hits"].as_array().unwrap().iter().any(|h| {
            h["page_id"].as_str() == Some("markdown/instances/note/engineering-onboarding.md")
        }),
        "restored English page must be searchable: {res_en}"
    );

    let res_blob = cli.run_json(&[
        "--workspace",
        "personal",
        "search",
        "Fachliteratur Arbeitsmittel",
        "--k",
        "10",
    ]);
    assert!(
        res_blob["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["skill"].as_str() == Some("document")),
        "restored document blob must be searchable: {res_blob}"
    );

    cli.run_json(&["down"]);
}

fn build_malicious_tar_gz(path: &Path, entry_path: &str, body: &[u8]) {
    let f = std::fs::File::create(path).unwrap();
    let enc = GzEncoder::new(f, Compression::default());
    let mut builder = tar::Builder::new(enc);
    let mut header = tar::Header::new_gnu();
    header.set_size(body.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    // Write raw header name to bypass tar crate's own normalization guard so we
    // genuinely test `escurel restore`'s traversal / absolute-path checks.
    let name_bytes = entry_path.as_bytes();
    let raw = header.as_gnu_mut().unwrap();
    let len = name_bytes.len().min(raw.name.len());
    raw.name[..len].copy_from_slice(&name_bytes[..len]);
    raw.name[len..].fill(0);
    header.set_cksum();
    builder.append(&header, body).unwrap();
    let enc = builder.into_inner().unwrap();
    enc.finish().unwrap();
}

#[test]
fn restore_rejects_path_traversal_and_absolute_paths() {
    let cli = IsolatedCli::new();
    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);

    let traversal_archive = cli._root.path().join("traversal.tar.gz");
    build_malicious_tar_gz(&traversal_archive, "markdown/../../evil.txt", b"pwned");
    let out1 = cli.cmd(&[
        "restore",
        traversal_archive.to_str().unwrap(),
        "--workspace",
        "personal",
        "--force",
    ]);
    assert!(!out1.status.success(), "traversal archive must be rejected");
    let err1 = String::from_utf8_lossy(&out1.stderr);
    assert!(
        err1.contains("traversal") || err1.contains("..") || err1.contains("unsafe"),
        "expected path traversal error, got: {err1}"
    );
    assert!(!cli.workspace_dir("personal").join("evil.txt").exists());
    assert!(!cli._root.path().join("evil.txt").exists());

    let abs_archive = cli._root.path().join("absolute.tar.gz");
    let escaped_target = cli._root.path().join("escaped.txt");
    build_malicious_tar_gz(&abs_archive, escaped_target.to_str().unwrap(), b"pwned");
    let out2 = cli.cmd(&[
        "restore",
        abs_archive.to_str().unwrap(),
        "--workspace",
        "personal",
        "--force",
    ]);
    assert!(
        !out2.status.success(),
        "absolute path archive must be rejected"
    );
    let err2 = String::from_utf8_lossy(&out2.stderr);
    assert!(
        err2.contains("absolute") || err2.contains("unsafe"),
        "expected absolute-path error, got: {err2}"
    );
    assert!(!escaped_target.exists());

    // Symlink entry inside archive must also be rejected.
    let symlink_archive = cli._root.path().join("symlink.tar.gz");
    {
        let f = std::fs::File::create(&symlink_archive).unwrap();
        let enc = GzEncoder::new(f, Compression::default());
        let mut builder = tar::Builder::new(enc);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        builder
            .append_link(&mut header, "markdown/link.md", "/etc/passwd")
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();
    }
    let out3 = cli.cmd(&[
        "restore",
        symlink_archive.to_str().unwrap(),
        "--workspace",
        "personal",
        "--force",
    ]);
    assert!(!out3.status.success(), "symlink archive must be rejected");
    let err3 = String::from_utf8_lossy(&out3.stderr);
    assert!(
        err3.contains("non-regular") || err3.contains("Symlink") || err3.contains("unsafe"),
        "expected symlink rejection error, got: {err3}"
    );
}

#[test]
fn up_accepts_confirm_reembed_flag() {
    let cli = IsolatedCli::new();
    let help = cli.cmd(&["up", "--help"]);
    assert!(help.status.success());
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(
        stdout.contains("--confirm-reembed"),
        "expected --confirm-reembed in `escurel up --help`: {stdout}"
    );
}

#[test]
fn mirror_login_writes_peer_sync_config_and_supports_dry_run() {
    let cli = IsolatedCli::new();
    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    // 1. Dry run previews without touching config.toml.
    let before = std::fs::read_to_string(cli.config_path()).unwrap();
    let dry = cli.run_json(&[
        "mirror",
        "login",
        "onedrive",
        "--workspace",
        "personal",
        "--folder",
        "Escurel/Privat",
        "--dry-run",
    ]);
    assert_eq!(dry["status"], "dry_run");
    assert_eq!(dry["sync"]["kind"], "onedrive");
    assert_eq!(dry["sync"]["folder"], "Escurel/Privat");
    assert_eq!(dry["sync"]["mode"], "peer");
    assert_eq!(
        std::fs::read_to_string(cli.config_path()).unwrap(),
        before,
        "--dry-run must not modify config.toml"
    );

    // 2. Preview Google Drive with `--client-id`, `--sync-secs`, and `--device-name` under `--dry-run`.
    // (Live RFC 8628 device flow + Drive folder resolution E2E lives in `mirror_login_e2e.rs`.)
    let gdrive_dry = cli.run_json(&[
        "mirror",
        "login",
        "gdrive",
        "--workspace",
        "personal",
        "--folder",
        "Acme/SharedKB",
        "--client-id",
        "public-client-xyz",
        "--device-name",
        "laptop-de",
        "--sync-secs",
        "15",
        "--dry-run",
    ]);
    assert_eq!(gdrive_dry["status"], "dry_run");
    assert_eq!(gdrive_dry["sync"]["kind"], "gdrive");
    assert_eq!(gdrive_dry["sync"]["folder"], "Acme/SharedKB");
    assert_eq!(gdrive_dry["sync"]["mode"], "peer");
    assert_eq!(gdrive_dry["sync"]["client_id"], "public-client-xyz");
    assert_eq!(gdrive_dry["sync"]["device_name"], "laptop-de");
    assert_eq!(gdrive_dry["sync"]["sync_secs"], 15);
    assert_eq!(
        std::fs::read_to_string(cli.config_path()).unwrap(),
        before,
        "--dry-run must not modify config.toml"
    );

    let status = cli.run_json(&["status"]);
    assert_eq!(status["default_workspace"], "personal");
}

#[test]
fn backup_manifest_checks_workspace_and_restore_preserves_healthy_duckdb_drafts_and_secrets_md() {
    let cli = IsolatedCli::new();
    let backup_dir = cli._root.path().join("backups");

    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);
    cli.run_json(&["up"]);
    cli.run_with_stdin(
        &[
            "--workspace",
            "personal",
            "page",
            "update",
            "markdown/skills/note.md",
        ],
        "---\nkind: skill\nid: note\ndescription: Note.\nrequired_frontmatter: [id, title]\n---\n# note\n",
    );
    cli.run_with_stdin(
        &[
            "--workspace",
            "personal",
            "page",
            "update",
            "markdown/instances/note/secrets-management.md",
        ],
        "---\nkind: instance\nskill: note\nid: secrets-management\ntitle: Secrets Management\n---\n# Secrets Management\n\nRotate bearer tokens regularly.\n",
    );
    cli.run_json(&["down"]);

    let backup_out = cli.run_json(&[
        "backup",
        "--workspace",
        "personal",
        "--out",
        backup_dir.to_str().unwrap(),
    ]);
    assert_eq!(backup_out["scope"], "canonical_corpus");
    let archive = PathBuf::from(backup_out["archive"].as_str().unwrap());
    let entries = list_tar_gz_entries(&archive);
    assert!(
        entries.contains("manifest.json"),
        "backup archive must include manifest.json: {entries:?}"
    );
    assert!(
        entries.contains("markdown/instances/note/secrets-management.md"),
        "secrets-management.md must be archived: {entries:?}"
    );

    // Mismatched target workspace without --force must refuse.
    let mismatch = cli.cmd(&["restore", archive.to_str().unwrap(), "--workspace", "work"]);
    assert!(
        !mismatch.status.success(),
        "restore into mismatched workspace without --force must be refused"
    );
    let mismatch_err = String::from_utf8_lossy(&mismatch.stderr);
    assert!(
        mismatch_err.contains("personal") && mismatch_err.contains("work"),
        "expected workspace mismatch message, got: {mismatch_err}"
    );

    // Insert non-derived canonical rows into the healthy `escurel.duckdb` (`drafts` + `external_credentials`),
    // and wipe the restored page from markdown/ to verify scoped rebuild restores it while keeping DB rows.
    let db_path = cli.workspace_dir("personal").join("escurel.duckdb");
    {
        let conn = duckdb::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "INSERT INTO drafts (draft_id, target_page_id, content, content_sha256) \
             VALUES ('draft-keep-1', 'markdown/instances/note/secrets-management.md', 'draft body', 'sha-abc'); \
             INSERT INTO external_credentials (name, connector, secret) \
             VALUES ('cred-keep-1', 'postgres', 'postgres://user:pass@localhost/db');",
        )
        .unwrap();
    }
    let notes_md = cli
        ._root
        .path()
        .join("Escurel/personal/markdown/instances/note/secrets-management.md");
    std::fs::remove_file(&notes_md).unwrap();

    let restore_out = cli.run_json(&[
        "restore",
        archive.to_str().unwrap(),
        "--workspace",
        "personal",
        "--force",
    ]);
    assert_eq!(restore_out["scope"], "canonical_corpus");
    assert_eq!(restore_out["preserved_db"], true);
    assert_eq!(restore_out["rebuild_corpus_marker"], true);
    assert_eq!(restore_out["dropped_stale_db"], false);
    assert!(db_path.exists(), "healthy escurel.duckdb must be preserved");
    assert!(
        cli.workspace_dir("personal")
            .join(".rebuild-corpus-on-boot")
            .exists(),
        ".rebuild-corpus-on-boot marker must be written"
    );
    assert!(notes_md.exists(), "secrets-management.md must be restored");

    // Reboot `escurel up`: scoped rebuild must make restored page searchable while preserving drafts & credentials!
    cli.run_json(&["up"]);
    let mut found = false;
    for _ in 0..30 {
        let res = cli.run_json(&[
            "--workspace",
            "personal",
            "search",
            "Rotate bearer tokens",
            "--k",
            "10",
        ]);
        if res["hits"].as_array().is_some_and(|hits| {
            hits.iter().any(|h| {
                h["page_id"].as_str() == Some("markdown/instances/note/secrets-management.md")
            })
        }) {
            found = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    assert!(
        found,
        "restored secrets-management.md must be searchable after scoped rebuild"
    );
    cli.run_json(&["down"]);

    let conn = duckdb::Connection::open(&db_path).unwrap();
    let draft_count: i64 = conn
        .query_row(
            "SELECT count(*) FROM drafts WHERE draft_id = 'draft-keep-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let cred_count: i64 = conn
        .query_row(
            "SELECT count(*) FROM external_credentials WHERE name = 'cred-keep-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(draft_count, 1, "drafts row must survive restore + reboot");
    assert_eq!(
        cred_count, 1,
        "external_credentials row must survive restore + reboot"
    );
}

#[test]
fn restore_after_wiping_escurel_root_and_config_toml_recovers_canonical_files() {
    let cli = IsolatedCli::new();
    let escurel_root = cli._root.path().join("Escurel");
    let visible_personal = escurel_root.join("personal");
    let config_path = cli.config_home.join("escurel/config.toml");
    let backup_dir = cli._root.path().join("backups");

    cli.run_json(&[
        "init",
        "--pack",
        "personal-kb",
        "--provider",
        "zero",
        "--listen",
        "127.0.0.1:0",
    ]);
    cli.run_json(&["up"]);

    let page_id = "markdown/instances/decision/disaster-recovery.md";
    cli.run_with_stdin(
        &["--workspace", "personal", "page", "update", page_id],
        "---\nkind: instance\nid: disaster-recovery\nskill: decision\nat: \"2026-12-19T12:00:00Z\"\ntitle: \"Disaster recovery test\"\nstatus: active\n---\nPhoenix recovery sentinel.\n",
    );
    let visible_md = visible_personal.join(page_id);
    assert!(visible_md.is_file());

    let backup = cli.run_json(&[
        "backup",
        "--workspace",
        "personal",
        "--out",
        backup_dir.to_str().unwrap(),
    ]);
    let archive = backup["archive"].as_str().unwrap().to_owned();
    cli.run_json(&["down"]);

    // 1. Wipe ONLY ~/Escurel/ (keeping config.toml) — must succeed without ENOENT.
    std::fs::remove_dir_all(&escurel_root).unwrap();
    assert!(!escurel_root.exists());
    let restore_no_root = cli.run_json(&["restore", &archive, "--force"]);
    assert_eq!(restore_no_root["status"], "restored");
    assert_eq!(restore_no_root["restored_config"], false);
    assert!(
        visible_md.is_file(),
        "restore must recreate ~/Escurel/personal/"
    );

    // 2. Simulate total machine loss of BOTH ~/Escurel/ and config.toml (and derived DB dir).
    std::fs::remove_dir_all(&escurel_root).unwrap();
    std::fs::remove_file(&config_path).unwrap();
    let ws_dir = cli.workspace_dir("personal");
    if ws_dir.exists() {
        std::fs::remove_dir_all(&ws_dir).unwrap();
    }
    assert!(!escurel_root.exists());
    assert!(!config_path.exists());

    // Restore must succeed without ENOENT, restore config.toml, AND put markdown back in ~/Escurel/personal/.
    let restore = cli.run_json(&["restore", &archive, "--force"]);
    assert_eq!(restore["status"], "restored");
    assert_eq!(restore["restored_config"], true);
    assert!(config_path.is_file(), "config.toml must be restored");
    assert!(
        visible_md.is_file(),
        "restored canonical file must be in {} (not orphaned in tenants/)",
        visible_md.display()
    );

    // Boot `escurel up` and verify restored page is searchable immediately.
    cli.run_json(&["up"]);
    let search = cli.run_json(&["search", "Phoenix recovery sentinel", "--k", "5"]);
    assert!(
        search["hits"]
            .as_array()
            .is_some_and(|hits| hits.iter().any(|h| h["page_id"] == page_id)),
        "restored page not searchable after disaster recovery: {search}"
    );
    cli.run_json(&["down"]);
}

#[test]
fn backup_prune_never_touches_prefix_sharing_workspace() {
    let cli = IsolatedCli::new();
    cli.run_json(&["init", "--workspace", "acme", "--provider", "zero"]);
    cli.run_json(&["workspace", "add", "acme-team"]);
    let mut archives = Vec::new();
    for ws in ["acme-team"; 7].into_iter().chain(["acme"]) {
        let out = cli.run_json(&["--workspace", ws, "backup", "--keep", "7"]);
        assert_eq!(out["pruned"].as_array().unwrap().len(), 0, "{out}");
        archives.push(PathBuf::from(out["archive"].as_str().unwrap()));
    }
    for archive in &archives {
        assert!(archive.is_file(), "{} was pruned", archive.display());
    }

    // Pruning still works, and only within the named workspace.
    let out = cli.run_json(&["--workspace", "acme-team", "backup", "--keep", "1"]);
    assert_eq!(out["pruned"].as_array().unwrap().len(), 7, "{out}");
    assert!(Path::new(out["archive"].as_str().unwrap()).is_file());
    assert!(archives[7].is_file());
}
