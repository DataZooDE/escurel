//! Real end-to-end integration tests for smart `escurel ingest`:
//! - optional `--content-type` (extension-based MIME inference + override + clean error on unknown)
//! - multi-file and `--recursive` directory walking
//! - default ignore rules (`~$*`, `.DS_Store`, `Thumbs.db`, `*.tmp`)
//! - incremental skip on unchanged re-runs
//! - structured JSON summary and `--format table` output
//! - 100% backwards-compatible single-file invocation.

use std::time::{Duration, Instant};

use assert_cmd::Command;
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::Value;

const TENANT: &str = "personal";

const DOCUMENT_SKILL: &str = include_str!("../../../../examples/personal-kb/skills/document.md");
const NOTE_SKILL: &str = include_str!("../../../../examples/personal-kb/skills/note.md");

const MEMO_DOCX: &[u8] = include_bytes!("../../../escurel-server/tests/fixtures/memo.docx");
const REPORT_PDF: &[u8] = include_bytes!("../../../escurel-server/tests/fixtures/report.pdf");

struct Harness {
    process: EscurelProcess,
    addr: String,
    bearer: String,
}

async fn start() -> Harness {
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("document", DOCUMENT_SKILL)
                .skill("note", NOTE_SKILL)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            fts_refresh: Some(Duration::from_millis(200)),
            ..Default::default()
        },
    })
    .await;
    let addr = process
        .base_url()
        .strip_prefix("http://")
        .unwrap()
        .to_owned();
    let bearer = process.mint_token(TENANT, Role::Admin);
    Harness {
        process,
        addr,
        bearer,
    }
}

async fn run_cli(h: &Harness, args: Vec<String>) -> std::process::Output {
    let addr = h.addr.clone();
    let bearer = h.bearer.clone();
    tokio::task::spawn_blocking(move || {
        Command::cargo_bin("escurel")
            .unwrap()
            .env("ESCUREL_SERVER", format!("http://{addr}"))
            .env("ESCUREL_TOKEN", bearer)
            .args(&args)
            .output()
            .unwrap()
    })
    .await
    .unwrap()
}

fn json_ok(out: &std::process::Output) -> Value {
    assert!(
        out.status.success(),
        "command failed (status={:?}):\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    serde_json::from_slice(&out.stdout).expect("stdout is valid JSON")
}

async fn wait_search_finds(h: &Harness, query: &str, expected_page_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let res = json_ok(
            &run_cli(
                h,
                vec!["search".into(), query.into(), "--k".into(), "10".into()],
            )
            .await,
        );
        let hits = res["hits"].as_array().cloned().unwrap_or_default();
        if hits.iter().any(|hit| hit["page_id"] == expected_page_id) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "search for `{query}` did not find `{expected_page_id}` within timeout; last={res}"
        );
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn smart_recursive_ingest_without_content_type_ignores_temp_and_skips_unchanged() {
    let h = start().await;
    let dir = tempfile::tempdir().unwrap();

    let docs_dir = dir.path().join("docs");
    let reports_dir = dir.path().join("reports");
    let notes_dir = dir.path().join("notes");
    std::fs::create_dir_all(&docs_dir).unwrap();
    std::fs::create_dir_all(&reports_dir).unwrap();
    std::fs::create_dir_all(&notes_dir).unwrap();

    // Valid realistic files (.docx, .pdf, .md, .txt)
    let docx_path = docs_dir.join("memo.docx");
    let pdf_path = reports_dir.join("report.pdf");
    let md_path = notes_dir.join("architecture.md");
    let txt_path = notes_dir.join("logistics.txt");

    std::fs::write(&docx_path, MEMO_DOCX).unwrap();
    std::fs::write(&pdf_path, REPORT_PDF).unwrap();
    std::fs::write(
        &md_path,
        "# Architektur Notiz\n\nDieses Dokument beschreibt klangfarbenmelodie fuer hybride Suche.\n",
    )
    .unwrap();
    std::fs::write(
        &txt_path,
        "Supply chain routing update for zephyrlane corridor Q4.\n",
    )
    .unwrap();

    // Ignored OS / Office temp files
    std::fs::write(docs_dir.join("~$draft.docx"), b"lock").unwrap();
    std::fs::write(dir.path().join(".DS_Store"), b"finder").unwrap();
    std::fs::write(notes_dir.join("scratch.tmp"), b"temp").unwrap();
    std::fs::write(reports_dir.join("Thumbs.db"), b"thumbs").unwrap();

    // 1. First recursive ingest WITHOUT --content-type
    let first = json_ok(
        &run_cli(
            &h,
            vec![
                "ingest".into(),
                dir.path().to_string_lossy().into_owned(),
                "--recursive".into(),
            ],
        )
        .await,
    );

    let files = first["files"].as_array().expect("files array");
    let indexed_files: Vec<&Value> = files.iter().filter(|f| f["status"] == "indexed").collect();
    let kreuzberg_enabled = indexed_files
        .iter()
        .any(|f| f["path"].as_str().is_some_and(|p| p.ends_with("memo.docx")));

    if kreuzberg_enabled {
        assert_eq!(first["indexed"], 4, "first run indexed count: {first}");
        assert_eq!(first["failed"], 0, "first run failed count: {first}");
        assert_eq!(first["skipped"], 4, "first run ignored temp count: {first}");
        assert_eq!(indexed_files.len(), 4, "files: {first}");
    } else {
        // Standalone `cargo test -p escurel-cli` (without `--features escurel-test-support/document-pdf`
        // or `--workspace` feature unification) has kreuzberg off: text/markdown & text/plain ingest,
        // while docx/pdf still verify MIME inference cleanly.
        assert_eq!(first["indexed"], 2, "first run text indexed count: {first}");
        assert_eq!(first["skipped"], 4, "first run ignored temp count: {first}");
        assert_eq!(
            first["failed"], 2,
            "first run non-kreuzberg binary count: {first}"
        );
    }

    // Ensure no temp/OS file was indexed
    for f in &indexed_files {
        let p = f["path"].as_str().unwrap_or_default();
        assert!(
            !p.contains("~$")
                && !p.ends_with(".DS_Store")
                && !p.ends_with(".tmp")
                && !p.ends_with("Thumbs.db"),
            "temp file should never be indexed: {f}"
        );
    }

    // Grab page_ids for each ingested file
    let page_id_for = |suffix: &str| -> String {
        indexed_files
            .iter()
            .find(|f| f["path"].as_str().is_some_and(|p| p.ends_with(suffix)))
            .and_then(|f| f["page_id"].as_str())
            .unwrap_or_else(|| panic!("missing indexed entry for {suffix}: {first}"))
            .to_owned()
    };

    let md_pid = page_id_for("architecture.md");
    let txt_pid = page_id_for("logistics.txt");
    wait_search_finds(&h, "klangfarbenmelodie", &md_pid).await;
    wait_search_finds(&h, "zephyrlane", &txt_pid).await;

    if kreuzberg_enabled {
        let docx_pid = page_id_for("memo.docx");
        let pdf_pid = page_id_for("report.pdf");

        let expand_docx =
            json_ok(&run_cli(&h, vec!["page".into(), "expand".into(), docx_pid.clone()]).await);
        let docx_block = expand_docx["blocks"][0]["content"]
            .as_str()
            .expect("docx extracted text");
        let docx_word = docx_block
            .split_whitespace()
            .find(|w| w.len() >= 5 && w.chars().all(|c| c.is_ascii_alphanumeric()))
            .expect("word from docx");

        let expand_pdf =
            json_ok(&run_cli(&h, vec!["page".into(), "expand".into(), pdf_pid.clone()]).await);
        let pdf_block = expand_pdf["blocks"][0]["content"]
            .as_str()
            .expect("pdf extracted text");
        let pdf_word = pdf_block
            .split_whitespace()
            .find(|w| w.len() >= 5 && w.chars().all(|c| c.is_ascii_alphanumeric()))
            .expect("word from pdf");

        wait_search_finds(&h, docx_word, &docx_pid).await;
        wait_search_finds(&h, pdf_word, &pdf_pid).await;
    }

    // Verify instance list only contains the valid documents (no temp/OS files;
    // when kreuzberg is off, binary docs still retain extraction_failed placeholders).
    let instances = json_ok(
        &run_cli(
            &h,
            vec![
                "instance".into(),
                "list".into(),
                "--skill".into(),
                "document".into(),
            ],
        )
        .await,
    );
    assert_eq!(
        instances["instances"].as_array().unwrap().len(),
        4,
        "expected exactly 4 document instances (no temp files): {instances}"
    );

    // 2. Second recursive ingest -> idempotent incremental skip
    let second = json_ok(
        &run_cli(
            &h,
            vec![
                "ingest".into(),
                dir.path().to_string_lossy().into_owned(),
                "-r".into(),
            ],
        )
        .await,
    );
    assert_eq!(second["indexed"], 0, "second run must index 0: {second}");
    let expected_skipped = if kreuzberg_enabled { 8 } else { 6 };
    assert_eq!(
        second["skipped"], expected_skipped,
        "second run must skip unchanged + temp entries: {second}"
    );

    let second_files = second["files"].as_array().unwrap();
    let expected_unchanged = if kreuzberg_enabled {
        vec![
            "architecture.md",
            "logistics.txt",
            "memo.docx",
            "report.pdf",
        ]
    } else {
        vec!["architecture.md", "logistics.txt"]
    };
    for suffix in expected_unchanged {
        let entry = second_files
            .iter()
            .find(|f| f["path"].as_str().is_some_and(|p| p.ends_with(suffix)))
            .unwrap_or_else(|| panic!("missing entry for {suffix} on second run: {second}"));
        assert_eq!(entry["status"], "skipped", "entry: {entry}");
        assert!(
            entry["reason"] == "unchanged" || entry["reason"] == "already_indexed",
            "expected unchanged/already_indexed reason: {entry}"
        );
    }

    // 3. `--format table` produces readable summary
    let table_out = run_cli(
        &h,
        vec![
            "--format".into(),
            "table".into(),
            "ingest".into(),
            dir.path().to_string_lossy().into_owned(),
            "-r".into(),
        ],
    )
    .await;
    assert!(
        table_out.status.success(),
        "table ingest failed: {}",
        String::from_utf8_lossy(&table_out.stderr)
    );
    let table_text = String::from_utf8_lossy(&table_out.stdout);
    assert!(
        table_text.contains("indexed: 0"),
        "table output:\n{table_text}"
    );
    assert!(
        table_text.contains(&format!("skipped: {expected_skipped}")),
        "table output:\n{table_text}"
    );
    assert!(table_text.contains("files:"), "table output:\n{table_text}");

    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn smart_ingest_unknown_extension_error_override_and_multi_file_args() {
    let h = start().await;
    let dir = tempfile::tempdir().unwrap();

    let unknown = dir.path().join("mystery.xyz");
    std::fs::write(&unknown, "opaque content").unwrap();

    // Unknown extension without --content-type fails cleanly with actionable error
    let err_out = run_cli(
        &h,
        vec!["ingest".into(), unknown.to_string_lossy().into_owned()],
    )
    .await;
    assert!(
        !err_out.status.success(),
        "unknown extension without --content-type must fail"
    );
    let stderr = String::from_utf8_lossy(&err_out.stderr);
    assert!(
        stderr.contains("--content-type"),
        "error should suggest --content-type: {stderr}"
    );

    // Explicit --content-type overrides unknown extension (single-file backwards compatible)
    let overridden = json_ok(
        &run_cli(
            &h,
            vec![
                "ingest".into(),
                unknown.to_string_lossy().into_owned(),
                "--content-type".into(),
                "text/plain".into(),
            ],
        )
        .await,
    );
    assert_eq!(
        overridden["status"], "materialised",
        "override: {overridden}"
    );

    // Multiple explicit file paths without --content-type
    let f1 = dir.path().join("one.txt");
    let f2 = dir.path().join("two.markdown");
    std::fs::write(&f1, "First plain document").unwrap();
    std::fs::write(&f2, "# Second markdown document").unwrap();

    let multi = json_ok(
        &run_cli(
            &h,
            vec![
                "ingest".into(),
                f1.to_string_lossy().into_owned(),
                f2.to_string_lossy().into_owned(),
            ],
        )
        .await,
    );
    assert_eq!(multi["indexed"], 2, "multi-file summary: {multi}");
    assert_eq!(multi["failed"], 0, "multi-file summary: {multi}");

    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn smart_ingest_skips_symlinks_avoids_cycles_and_skips_unsupported_extensions_in_dir_mode() {
    let h = start().await;
    let workspace_root = tempfile::tempdir().unwrap();
    let dir = workspace_root.path().join("corpus");
    let outside = workspace_root.path().join("outside");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&outside).unwrap();

    std::fs::write(dir.join("note.md"), "# Kept Note\n\nValid markdown note.\n").unwrap();
    std::fs::write(dir.join("photo.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    std::fs::write(dir.join("archive.zip"), b"PK\x03\x04").unwrap();
    std::fs::write(dir.join(".gitignore"), b"target/\n").unwrap();
    std::fs::write(
        outside.join("secret.md"),
        "# Outside Secret\n\nMust not be ingested.\n",
    )
    .unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, dir.join("escape_dir")).unwrap();
        std::os::unix::fs::symlink(&dir, dir.join("cycle_dir")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.md"), dir.join("escape_file.md")).unwrap();
    }

    let res = json_ok(
        &run_cli(
            &h,
            vec![
                "ingest".into(),
                dir.to_string_lossy().into_owned(),
                "--recursive".into(),
            ],
        )
        .await,
    );

    assert_eq!(res["indexed"], 1, "only regular note.md indexed: {res}");
    assert_eq!(
        res["failed"], 0,
        "unsupported extensions in dir mode must not fail: {res}"
    );
    assert_eq!(res["skipped"], 3, "png, zip, .gitignore skipped: {res}");

    let files = res["files"].as_array().unwrap();
    for unsupported in ["photo.png", "archive.zip", ".gitignore"] {
        let entry = files
            .iter()
            .find(|f| f["path"].as_str().is_some_and(|p| p.ends_with(unsupported)))
            .unwrap_or_else(|| panic!("missing skipped entry for {unsupported}: {res}"));
        assert_eq!(entry["status"], "skipped", "entry: {entry}");
        assert_eq!(entry["reason"], "unsupported_type", "entry: {entry}");
    }
    assert!(
        !files.iter().any(|f| {
            f["path"]
                .as_str()
                .is_some_and(|p| p.contains("secret.md") || p.contains("escape_file.md"))
        }),
        "symlinks must not be traversed or ingested: {res}"
    );

    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn smart_ingest_fail_on_error_exits_nonzero_while_emitting_summary() {
    let h = start().await;
    let dir = tempfile::tempdir().unwrap();

    let ok_file = dir.path().join("ok.md");
    let bad_file = dir.path().join("mystery.xyz");
    std::fs::write(&ok_file, "# Valid Note\n\nStill indexed.\n").unwrap();
    std::fs::write(&bad_file, "unknown ext").unwrap();

    let out = run_cli(
        &h,
        vec![
            "ingest".into(),
            ok_file.to_string_lossy().into_owned(),
            bad_file.to_string_lossy().into_owned(),
            "--fail-on-error".into(),
        ],
    )
    .await;

    assert!(
        !out.status.success(),
        "--fail-on-error must exit non-zero when failed > 0: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "expected structured JSON summary on stdout even with --fail-on-error ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    assert_eq!(summary["indexed"], 1, "summary: {summary}");
    assert_eq!(summary["failed"], 1, "summary: {summary}");

    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn single_file_ingest_fail_on_error_exits_nonzero_on_no_handler() {
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            fts_refresh: Some(Duration::from_millis(200)),
            ..Default::default()
        },
    })
    .await;
    let addr = process
        .base_url()
        .strip_prefix("http://")
        .unwrap()
        .to_owned();
    let bearer = process.mint_token(TENANT, Role::Admin);
    let h = Harness {
        process,
        addr,
        bearer,
    };

    let dir = tempfile::tempdir().unwrap();
    let md_file = dir.path().join("incident.md");
    std::fs::write(
        &md_file,
        "# Incident Briefing\n\nNo document skill seeded.\n",
    )
    .unwrap();

    let out = run_cli(
        &h,
        vec![
            "ingest".into(),
            md_file.to_string_lossy().into_owned(),
            "--fail-on-error".into(),
        ],
    )
    .await;

    assert!(
        !out.status.success(),
        "single-file --fail-on-error must exit non-zero on no_handler: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let body: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "expected structured JSON response on stdout even with --fail-on-error ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    assert_eq!(body["status"], "no_handler", "body: {body}");

    h.process.shutdown().await;
}

/// The indexed frontmatter `title` of an ingested page.
async fn page_title(h: &Harness, page_id: &str) -> Value {
    let page = json_ok(&run_cli(h, vec!["page".into(), "expand".into(), page_id.into()]).await);
    page["frontmatter"]["title"].clone()
}

async fn ingest_page_id(h: &Harness, args: &[&str]) -> String {
    let mut cmd = vec!["ingest".to_owned()];
    cmd.extend(args.iter().map(|s| (*s).to_owned()));
    let out = json_ok(&run_cli(h, cmd).await);
    assert_eq!(out["status"], "materialised", "{out}");
    out["page_id"].as_str().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn single_markdown_ingest_preserves_frontmatter_title() {
    let h = start().await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("q4.md");
    std::fs::write(
        &file,
        "---\ntitle: \"Q4: Übersicht\"\n---\n# Heading\n\nBody.\n",
    )
    .unwrap();
    let id = ingest_page_id(&h, &[file.to_str().unwrap()]).await;
    assert_eq!(page_title(&h, &id).await, "Q4: Übersicht");

    // Frontmatter that does not parse must never block the upload.
    let broken = dir.path().join("broken.md");
    std::fs::write(
        &broken,
        "---\ntitle: [unclosed\n---\n# Broken\n\nStill here.\n",
    )
    .unwrap();
    ingest_page_id(&h, &[broken.to_str().unwrap()]).await;
    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn batch_markdown_ingest_prefers_frontmatter_title_over_filename() {
    let h = start().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.md"),
        "---\ntitle: Titled\n---\n# A\n\nAlpha.\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("b.md"), "# B\n\nBeta.\n").unwrap();
    let out = json_ok(
        &run_cli(
            &h,
            vec!["ingest".into(), dir.path().to_string_lossy().into_owned()],
        )
        .await,
    );
    for file in out["files"].as_array().unwrap() {
        let want = if file["path"].as_str().unwrap().ends_with("a.md") {
            "Titled"
        } else {
            "b.md"
        };
        let id = file["page_id"].as_str().unwrap();
        assert_eq!(page_title(&h, id).await, want, "{file}");
    }
    assert_eq!(out["files"].as_array().unwrap().len(), 2);
    h.process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explicit_title_overrides_frontmatter() {
    let h = start().await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("x.md");
    std::fs::write(&file, "---\ntitle: From file\n---\n# X\n\nText.\n").unwrap();
    let id = ingest_page_id(&h, &[file.to_str().unwrap(), "--title", "From flag"]).await;
    assert_eq!(page_title(&h, &id).await, "From flag");
    h.process.shutdown().await;
}
