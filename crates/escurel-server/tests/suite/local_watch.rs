//! Integration tests for Phase 2C: Cross-Platform Local Folder Watcher
//! (`ESCUREL_MODE=local`, `sync = { kind = "local_folder", ... }`).
//!
//! Exercises the real `escurel-server` stack (real `notify` debounced watcher,
//! real `KreuzbergExtractor` for DOCX/PDF, real DuckDB per workspace, real
//! `watch-state.json` strictly outside the watched folder, real `/w/<ws>/mcp`
//! and `/w/<ws>/readyz`, and real `escurel-server --local` child process with
//! `SIGTERM`). No mocks.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use escurel_server::EscurelConfig;
use serde_json::{Value, json};
use tempfile::TempDir;

fn env_map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn source(map: HashMap<String, String>) -> impl Fn(&str) -> Option<String> {
    move |k: &str| map.get(k).cloned()
}

fn cargo_bin(name: &str) -> Command {
    use assert_cmd::cargo::CommandCargoExt as _;
    Command::cargo_bin(name).expect("locate binary")
}

fn read_listen_addr(child: &mut std::process::Child) -> String {
    let stdout = child.stdout.take().expect("child stdout piped");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read child stdout");
        assert!(
            n != 0,
            "escurel-server exited before printing its listen address"
        );
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            return rest.to_owned();
        }
    }
}

fn terminate(mut child: std::process::Child) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        let pid = child.id();
        let _ = Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status();
        for _ in 0..50 {
            match child.try_wait().expect("try_wait") {
                Some(status) => {
                    assert!(
                        status.success() || status.signal() == Some(15),
                        "escurel-server exited uncleanly: {status:?}"
                    );
                    return;
                }
                None => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

async fn mcp_call(
    http: &reqwest::Client,
    mcp_url: &str,
    token: &str,
    tool: &str,
    arguments: Value,
) -> Value {
    let resp = http
        .post(mcp_url)
        .bearer_auth(token)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": tool,
                "arguments": arguments,
            }
        }))
        .send()
        .await
        .expect("POST /mcp");
    assert_eq!(resp.status(), 200, "unexpected HTTP status calling {tool}");
    let body: Value = resp.json().await.expect("decode JSON-RPC response");
    assert!(
        body.get("error").is_none(),
        "unexpected JSON-RPC error calling {tool}: {body}"
    );
    assert_ne!(
        body["result"]["isError"],
        json!(true),
        "tool {tool} returned error: {body}"
    );
    body["result"]["structuredContent"].clone()
}

async fn wait_for_search_hit(
    http: &reqwest::Client,
    mcp_url: &str,
    token: &str,
    query: &str,
) -> Vec<Value> {
    for _ in 0..80 {
        let res = mcp_call(
            http,
            mcp_url,
            token,
            "search",
            json!({ "q": query, "k": 10 }),
        )
        .await;
        if let Some(hits) = res["hits"].as_array()
            && !hits.is_empty()
        {
            return hits.clone();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for search query `{query}` to return hits");
}

async fn wait_for_search_absent(http: &reqwest::Client, mcp_url: &str, token: &str, query: &str) {
    for _ in 0..80 {
        let res = mcp_call(
            http,
            mcp_url,
            token,
            "search",
            json!({ "q": query, "k": 10 }),
        )
        .await;
        if res["hits"].as_array().is_some_and(Vec::is_empty) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let last = mcp_call(
        http,
        mcp_url,
        token,
        "search",
        json!({ "q": query, "k": 10 }),
    )
    .await;
    panic!("timed out waiting for `{query}` to disappear from search; last={last}");
}

/// Minimal CRC-32 (IEEE 802.3) for building valid stored-mode ZIP (`.docx`) fixtures
/// with arbitrary German+English text and zero external test dependencies.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Build a valid `.docx` (OOXML ZIP archive) containing `paragraph_text`.
fn build_docx_bytes(paragraph_text: &str) -> Vec<u8> {
    let escaped = paragraph_text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let document_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>{escaped}</w:t></w:r></w:p>
  </w:body>
</w:document>"#
    );

    let entries: [(&str, &[u8]); 3] = [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("word/document.xml", document_xml.as_bytes()),
    ];

    let mut out = Vec::new();
    let mut central_dir = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let sum = crc32(data);
        let len = data.len() as u32;

        // Local file header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // compression = stored
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&sum.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header
        central_dir.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // flags
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // compression
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central_dir.extend_from_slice(&sum.to_le_bytes());
        central_dir.extend_from_slice(&len.to_le_bytes());
        central_dir.extend_from_slice(&len.to_le_bytes());
        central_dir.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // int attr
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // ext attr
        central_dir.extend_from_slice(&offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    // End of central directory record
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk
    out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    out
}

/// Build a valid single-page PDF 1.4 containing ASCII/WinAnsi text.
fn build_pdf_bytes(text: &str) -> Vec<u8> {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    let stream = format!("BT /F1 12 Tf 72 720 Td ({escaped}) Tj ET\n");
    let obj1 = "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
    let obj2 = "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n";
    let obj3 = "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n";
    let obj4 = format!(
        "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
        stream.len(),
        stream
    );
    let obj5 = "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n";

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for obj in [obj1, obj2, obj3, &obj4, obj5] {
        offsets.push(pdf.len());
        pdf.push_str(obj);
    }
    let xref_offset = pdf.len();
    pdf.push_str("xref\n0 6\n0000000000 65535 f \n");
    for off in offsets {
        pdf.push_str(&format!("{off:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    ));
    pdf.into_bytes()
}

fn collect_all_rel_paths(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn walk(base: &Path, cur: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(cur) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_path_buf());
            }
            if p.is_dir() {
                walk(base, &p, out);
            }
        }
    }
    walk(root, root, &mut out);
    out
}

fn assert_clean_synced_folder(sync_dir: &Path) {
    for rel in collect_all_rel_paths(sync_dir) {
        let s = rel.to_string_lossy();
        assert!(
            !s.contains(".duckdb")
                && !s.contains(".wal")
                && !s.contains(".escurel")
                && !s.ends_with("watch-state.json"),
            "synced folder must stay clean (zero DB/escurel/watch-state clutter), found `{s}`"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_folder_watcher_e2e_ingest_modify_conflict_delete_and_clean_dir() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_dir = root.path().join("OneDrive-Personal");
    std::fs::create_dir_all(&sync_dir).unwrap();

    let token_path = root.path().join("token");
    let token_value = "watch-e2e-token-0123456789abcdef";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 100 }}
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);

    let cfg = EscurelConfig::from_source(&source(env)).unwrap();
    let booted = cfg.build().await.expect("local server boots");
    let base = format!("http://{}", booted.handle.local_addr);
    let mcp_url = format!("{base}/w/personal/mcp");
    let readyz_url = format!("{base}/w/personal/readyz");
    let http = reqwest::Client::new();

    // 1. Drop realistic German + English `.docx`, `.pdf`, `.md`, `.txt` + ignored clutter files.
    let docx_bytes = build_docx_bytes(
        "Rahmenvertrag Cloud-Infrastruktur: SLA Verfuegbarkeit 99.9% and Kuendigungsfrist three months.",
    );
    let pdf_bytes = build_pdf_bytes(
        "Quartalsbericht Q3 DACH: Umsatzwachstum 24 percent and enterprise customer retention 97 percent.",
    );
    let plain_md =
        "# Projektplan Q3\n\nMeilenstein 1: DSGVO-Compliance und Lieferantenfreigabe pruefen.\n";
    let frontmatter_md = "---\nkind: instance\nskill: note\nid: architektur-notiz\ntitle: Architektur Notiz\n---\n# Architektur\n\nEreignisbus mit Ausfallsicherheit und Zero-Downtime Deployment.\n";
    let txt_bytes = "Meeting Notizen: Schluesseltausch und Datensicherung jeden Freitag.\n";

    std::fs::write(sync_dir.join("vertrag_entwurf.docx"), &docx_bytes).unwrap();
    std::fs::write(sync_dir.join("quartalsbericht.pdf"), &pdf_bytes).unwrap();
    std::fs::write(sync_dir.join("projektplan.md"), plain_md).unwrap();
    std::fs::write(sync_dir.join("architektur-notiz.md"), frontmatter_md).unwrap();
    std::fs::write(sync_dir.join("notizen.txt"), txt_bytes).unwrap();

    // Ignored temp/OS/VCS files:
    std::fs::write(
        sync_dir.join("~$locked.docx"),
        build_docx_bytes("Geheimer Lockfile Inhalt IgnoredTokenXYZ"),
    )
    .unwrap();
    std::fs::write(
        sync_dir.join(".DS_Store"),
        b"\x00\x00\x00\x01Bud1IgnoredDSStore",
    )
    .unwrap();
    std::fs::write(sync_dir.join("Thumbs.db"), b"IgnoredThumbsDb").unwrap();
    std::fs::write(sync_dir.join("scratch.tmp"), b"IgnoredTempContent").unwrap();
    std::fs::create_dir_all(sync_dir.join(".git")).unwrap();
    std::fs::write(
        sync_dir.join(".git/HEAD"),
        "ref: refs/heads/main IgnoredGitHead\n",
    )
    .unwrap();

    // 2. Assert `.docx`/`.pdf`/`.md`/`.txt` become searchable within debounce window.
    wait_for_search_hit(&http, &mcp_url, token_value, "Kuendigungsfrist").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "Umsatzwachstum").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "Lieferantenfreigabe").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "Ausfallsicherheit").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "Schluesseltausch").await;

    // Ignored files must not be searchable.
    for ignored_q in ["IgnoredTokenXYZ", "IgnoredTempContent", "IgnoredGitHead"] {
        let res = mcp_call(
            &http,
            &mcp_url,
            token_value,
            "search",
            json!({ "q": ignored_q, "k": 10 }),
        )
        .await;
        assert!(
            res["hits"].as_array().is_some_and(Vec::is_empty),
            "ignored file matched query `{ignored_q}`: {res}"
        );
    }

    // Check `/w/personal/readyz` watch summary.
    let ready: Value = http
        .get(&readyz_url)
        .bearer_auth(token_value)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready["ready"], json!(true));
    assert_eq!(
        ready["watch"]["path"].as_str(),
        Some(sync_dir.to_string_lossy().as_ref()),
        "readyz missing watch.path: {ready}"
    );
    assert_eq!(
        ready["watch"]["indexed_files"].as_u64(),
        Some(5),
        "expected 5 indexed files (excluding ignored files): {ready}"
    );
    assert!(
        ready["watch"]["last_sync_at"].as_str().is_some(),
        "readyz missing watch.last_sync_at: {ready}"
    );
    assert_eq!(ready["watch"]["conflicts"], json!([]));
    assert_eq!(ready["watch"]["errors"], json!([]));

    // Zero clutter in synced folder; watch-state.json lives in OS-local workspace dir;
    // Office files were never modified on disk.
    assert_clean_synced_folder(&sync_dir);
    assert!(
        data_dir
            .join("workspaces/personal/watch-state.json")
            .exists(),
        "watch-state.json must live in OS-local workspace dir"
    );
    assert_eq!(
        std::fs::read(sync_dir.join("vertrag_entwurf.docx")).unwrap(),
        docx_bytes,
        "watcher must never modify user DOCX file"
    );
    assert_eq!(
        std::fs::read(sync_dir.join("quartalsbericht.pdf")).unwrap(),
        pdf_bytes,
        "watcher must never modify user PDF file"
    );

    // 3. Modify `.md` and `.docx` -> assert updated text is searchable and old DOCX text retracted.
    std::fs::write(
        sync_dir.join("projektplan.md"),
        "# Projektplan Q3\n\nAktualisiert: Zertifizierung ISO27001 erfolgreich abgeschlossen.\n",
    )
    .unwrap();
    std::fs::write(
        sync_dir.join("vertrag_entwurf.docx"),
        build_docx_bytes("Nachtragsvereinbarung Sonderrabatt 2026 fuer Enterprise Lizenzen."),
    )
    .unwrap();

    wait_for_search_hit(&http, &mcp_url, token_value, "Zertifizierung ISO27001").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "Sonderrabatt").await;
    wait_for_search_absent(&http, &mcp_url, token_value, "Kuendigungsfrist").await;

    // 4. Drop OS conflict copies -> assert `/w/personal/readyz` surfaces them in `watch.conflicts`.
    std::fs::write(
        sync_dir.join("projektplan-MacBook-Pro.md"),
        "# Projektplan Q3 (MacBook Copy)\n\nKonfliktnotiz vom Laptop.\n",
    )
    .unwrap();
    std::fs::write(
        sync_dir.join("notizen (1).txt"),
        "Google Drive duplicate copy of meeting notes.\n",
    )
    .unwrap();
    std::fs::write(
        sync_dir.join("architektur-notiz.conflict-workstation-20261219.md"),
        "# Architektur (Conflict)\n\nConcurrent edit conflict.\n",
    )
    .unwrap();

    let mut ready_conflicts = Value::Null;
    for _ in 0..60 {
        let body: Value = http
            .get(&readyz_url)
            .bearer_auth(token_value)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let arr = body["watch"]["conflicts"].as_array();
        if arr.is_some_and(|a| a.len() >= 3) {
            ready_conflicts = body;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let conflicts = ready_conflicts["watch"]["conflicts"]
        .as_array()
        .expect("watch.conflicts array");
    let conflict_paths: Vec<&str> = conflicts
        .iter()
        .filter_map(|c| c["path"].as_str())
        .collect();
    assert!(
        conflict_paths.contains(&"projektplan-MacBook-Pro.md"),
        "missing OneDrive conflict copy in readyz: {ready_conflicts}"
    );
    assert!(
        conflict_paths.contains(&"notizen (1).txt"),
        "missing Google Drive conflict copy in readyz: {ready_conflicts}"
    );
    assert!(
        conflict_paths.contains(&"architektur-notiz.conflict-workstation-20261219.md"),
        "missing escurel conflict copy in readyz: {ready_conflicts}"
    );

    // 5. Delete a watched `.md` and `.docx` and resolve the OneDrive conflict copy ->
    //    assert escurel instances are soft-archived cleanly and conflict clears.
    std::fs::remove_file(sync_dir.join("projektplan.md")).unwrap();
    std::fs::remove_file(sync_dir.join("vertrag_entwurf.docx")).unwrap();
    std::fs::remove_file(sync_dir.join("projektplan-MacBook-Pro.md")).unwrap();

    wait_for_search_absent(&http, &mcp_url, token_value, "Zertifizierung ISO27001").await;
    wait_for_search_absent(&http, &mcp_url, token_value, "Sonderrabatt").await;

    // Verify archived husk exists in the direct canonical lane store (`archived: true`).
    let instances_dir = sync_dir.join("markdown/instances");
    let mut found_archived_note = false;
    let mut found_archived_doc = false;
    for entry in collect_all_rel_paths(&instances_dir) {
        let full = instances_dir.join(&entry);
        if full.is_file()
            && let Ok(text) = std::fs::read_to_string(&full)
            && text.contains("archived: true")
        {
            if text.contains("Zertifizierung ISO27001") {
                found_archived_note = true;
            }
            if text.contains("Sonderrabatt") || entry.to_string_lossy().contains("document/") {
                found_archived_doc = true;
            }
        }
    }
    assert!(found_archived_note, "deleted .md must be soft-archived");
    assert!(found_archived_doc, "deleted .docx must be soft-archived");

    // Verify resolved conflict no longer appears in `watch.conflicts`.
    let mut cleared = false;
    for _ in 0..40 {
        let body: Value = http
            .get(&readyz_url)
            .bearer_auth(token_value)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let has_macbook = body["watch"]["conflicts"]
            .as_array()
            .is_some_and(|a| a.iter().any(|c| c["path"] == "projektplan-MacBook-Pro.md"));
        if !has_macbook {
            cleared = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        cleared,
        "deleted conflict file must clear from watch.conflicts"
    );

    assert_clean_synced_folder(&sync_dir);
    booted.handle.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn startup_scan_skips_unchanged_and_reconciles_offline_edits_and_deletes() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_dir = root.path().join("ObsidianVault");
    std::fs::create_dir_all(&sync_dir).unwrap();

    std::fs::write(
        sync_dir.join("steady.md"),
        "# Steady Note\n\nUnchangedTokenAlpha remains stable across restarts.\n",
    )
    .unwrap();
    std::fs::write(
        sync_dir.join("edited.md"),
        "# Edited Note\n\nBeforeOfflineEditToken.\n",
    )
    .unwrap();
    std::fs::write(
        sync_dir.join("removed.md"),
        "# Removed Note\n\nOfflineDeleteTargetToken.\n",
    )
    .unwrap();

    let token_path = root.path().join("token");
    let token_value = "watch-restart-token-abcdef";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 80 }}
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);

    let http = reqwest::Client::new();

    let state_path = data_dir.join("workspaces/personal/watch-state.json");
    let steady_before: Value;

    // First boot: startup scan indexes all 3 files.
    {
        let cfg = EscurelConfig::from_source(&source(env.clone())).unwrap();
        let booted = cfg.build().await.unwrap();
        let mcp_url = format!("http://{}/w/personal/mcp", booted.handle.local_addr);
        wait_for_search_hit(&http, &mcp_url, token_value, "UnchangedTokenAlpha").await;
        wait_for_search_hit(&http, &mcp_url, token_value, "BeforeOfflineEditToken").await;
        wait_for_search_hit(&http, &mcp_url, token_value, "OfflineDeleteTargetToken").await;
        let ws_json: Value =
            serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
        steady_before = ws_json["files"]["steady.md"].clone();
        assert!(steady_before["sha256"].as_str().is_some());
        assert!(steady_before["page_id"].as_str().is_some());
        booted.handle.shutdown().await;
    }

    // Mutate while offline.
    std::fs::write(
        sync_dir.join("edited.md"),
        "# Edited Note\n\nAfterOfflineEditToken arrived while stopped.\n",
    )
    .unwrap();
    std::fs::remove_file(sync_dir.join("removed.md")).unwrap();

    // Second boot: reconciles offline edit + delete, keeps steady untouched.
    {
        let cfg = EscurelConfig::from_source(&source(env)).unwrap();
        let booted = cfg.build().await.unwrap();
        let base = format!("http://{}", booted.handle.local_addr);
        let mcp_url = format!("{base}/w/personal/mcp");

        wait_for_search_hit(&http, &mcp_url, token_value, "UnchangedTokenAlpha").await;
        wait_for_search_hit(&http, &mcp_url, token_value, "AfterOfflineEditToken").await;
        wait_for_search_absent(&http, &mcp_url, token_value, "OfflineDeleteTargetToken").await;

        let ready: Value = http
            .get(format!("{base}/w/personal/readyz"))
            .bearer_auth(token_value)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ready["watch"]["indexed_files"].as_u64(), Some(2));
        let ws_json: Value =
            serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
        assert_eq!(ws_json["files"]["steady.md"], steady_before);
        assert!(ws_json["files"]["removed.md"].is_null());
        booted.handle.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn binary_local_watcher_supports_custom_ignore_and_graceful_sigterm() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let sync_dir = root.path().join("GDrive");
    std::fs::create_dir_all(&sync_dir).unwrap();

    let token_path = root.path().join("token");
    let token_value = "bin-watch-token-778899";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 80, ignore = ["*.secret", "private/*"] }}
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    std::fs::create_dir_all(sync_dir.join("private")).unwrap();
    std::fs::write(
        sync_dir.join("private/secret.md"),
        "# Secret\n\nCustomIgnoredPathToken\n",
    )
    .unwrap();
    std::fs::write(sync_dir.join("keys.secret"), "CustomIgnoredExtToken\n").unwrap();
    std::fs::write(
        sync_dir.join("handbook.md"),
        "# Team Handbook\n\nOnboardingChecklistToken for new engineers.\n",
    )
    .unwrap();

    let mut child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server --local");

    let addr = read_listen_addr(&mut child);
    let base = format!("http://{addr}");
    let http = reqwest::Client::new();

    wait_for_search_hit(
        &http,
        &format!("{base}/w/personal/mcp"),
        token_value,
        "OnboardingChecklistToken",
    )
    .await;

    for ignored_q in ["CustomIgnoredPathToken", "CustomIgnoredExtToken"] {
        let res = mcp_call(
            &http,
            &format!("{base}/w/personal/mcp"),
            token_value,
            "search",
            json!({ "q": ignored_q, "k": 10 }),
        )
        .await;
        assert!(
            res["hits"].as_array().is_some_and(Vec::is_empty),
            "custom ignore matched `{ignored_q}`: {res}"
        );
    }

    let ready: Value = http
        .get(format!("{base}/w/personal/readyz"))
        .bearer_auth(token_value)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready["watch"]["indexed_files"].as_u64(), Some(1));

    terminate(child);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unreadable_subdir_skips_mass_soft_archive_and_surfaces_error_in_readyz() {
    use std::os::unix::fs::PermissionsExt;

    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_dir = root.path().join("OneDrive-Personal");
    let restricted = sync_dir.join("restricted");
    std::fs::create_dir_all(&restricted).unwrap();

    std::fs::write(
        sync_dir.join("top.md"),
        "# Top Note\n\nTopReadableTokenAlpha stays visible.\n",
    )
    .unwrap();
    std::fs::write(
        restricted.join("secret.md"),
        "# Restricted Note\n\nRestrictedNoMassArchiveToken must survive chmod 000.\n",
    )
    .unwrap();

    let token_path = root.path().join("token");
    let token_value = "watch-000-token-abcdef";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 80 }}
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);
    let http = reqwest::Client::new();

    // First boot indexes both files.
    {
        let cfg = EscurelConfig::from_source(&source(env.clone())).unwrap();
        let booted = cfg.build().await.unwrap();
        let mcp_url = format!("http://{}/w/personal/mcp", booted.handle.local_addr);
        wait_for_search_hit(&http, &mcp_url, token_value, "TopReadableTokenAlpha").await;
        wait_for_search_hit(&http, &mcp_url, token_value, "RestrictedNoMassArchiveToken").await;
        booted.handle.shutdown().await;
    }

    // Make `restricted/` unreadable (`000`) and reboot.
    std::fs::set_permissions(&restricted, std::fs::Permissions::from_mode(0o000)).unwrap();

    let result = async {
        let cfg = EscurelConfig::from_source(&source(env)).unwrap();
        let booted = cfg.build().await.unwrap();
        let base = format!("http://{}", booted.handle.local_addr);
        let mcp_url = format!("{base}/w/personal/mcp");
        let readyz_url = format!("{base}/w/personal/readyz");

        let mut ready = Value::Null;
        for _ in 0..60 {
            let body: Value = http
                .get(&readyz_url)
                .bearer_auth(token_value)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if body["watch"]["last_sync_at"].as_str().is_some() {
                ready = body;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // Error must be surfaced in `/readyz`.
        assert!(
            ready["watch"]["errors"]
                .as_array()
                .is_some_and(|e| !e.is_empty()),
            "expected walk error in readyz watch.errors: {ready}"
        );
        assert!(
            ready["notices"]
                .as_array()
                .is_some_and(|n| n.iter().any(|v| v == "watch_errors")),
            "expected watch_errors notice in readyz: {ready}"
        );

        // Existing page in the unreadable subdir MUST NOT be soft-archived!
        let hits = mcp_call(
            &http,
            &mcp_url,
            token_value,
            "search",
            json!({ "q": "RestrictedNoMassArchiveToken", "k": 10 }),
        )
        .await;
        assert!(
            hits["hits"].as_array().is_some_and(|h| !h.is_empty()),
            "page inside unreadable subdir was mass soft-archived: {hits}"
        );

        booted.handle.shutdown().await;
    }
    .await;

    // Restore permissions so TempDir cleans up cleanly.
    let _ = std::fs::set_permissions(&restricted, std::fs::Permissions::from_mode(0o755));
    result
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn conflict_copy_with_explicit_id_never_overwrites_canonical_in_either_order() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_dir = root.path().join("Vault");
    std::fs::create_dir_all(&sync_dir).unwrap();

    // Order A (startup scan): `foo.conflict-dev-1.md` sorts lexicographically BEFORE `foo.md`,
    // and BOTH carry explicit frontmatter `id: foo`.
    let canonical_a = "---\nkind: instance\nskill: note\nid: foo\ntitle: Canonical Foo\n---\n\
        # Canonical Foo\n\nCanonicalFooContentAlpha must never be overwritten.\n";
    let conflict_a = "---\nkind: instance\nskill: note\nid: foo\ntitle: Conflicted Foo\n---\n\
        # Conflicted Foo\n\nConflictFooContentBeta from another device.\n";

    std::fs::write(sync_dir.join("foo.md"), canonical_a).unwrap();
    std::fs::write(sync_dir.join("foo.conflict-dev-1.md"), conflict_a).unwrap();

    // Order B (live events): first write canonical `bar.md`, wait for index, then write `bar.conflict-dev-2.md`
    // with the exact same explicit frontmatter `id: bar`.
    let canonical_b = "---\nkind: instance\nskill: note\nid: bar\ntitle: Canonical Bar\n---\n\
        # Canonical Bar\n\nCanonicalBarContentGamma must stay intact.\n";
    let conflict_b = "---\nkind: instance\nskill: note\nid: bar\ntitle: Conflicted Bar\n---\n\
        # Conflicted Bar\n\nConflictBarContentDelta arrived later.\n";
    std::fs::write(sync_dir.join("bar.md"), canonical_b).unwrap();

    let token_path = root.path().join("token");
    let token_value = "watch-conflict-id-token";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 80 }}
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);
    let cfg = EscurelConfig::from_source(&source(env)).unwrap();
    let booted = cfg.build().await.unwrap();
    let base = format!("http://{}", booted.handle.local_addr);
    let mcp_url = format!("{base}/w/personal/mcp");
    let readyz_url = format!("{base}/w/personal/readyz");
    let http = reqwest::Client::new();

    wait_for_search_hit(&http, &mcp_url, token_value, "CanonicalFooContentAlpha").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "ConflictFooContentBeta").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "CanonicalBarContentGamma").await;

    // Now drop `bar.conflict-dev-2.md` after `bar.md` is already indexed.
    std::fs::write(sync_dir.join("bar.conflict-dev-2.md"), conflict_b).unwrap();
    wait_for_search_hit(&http, &mcp_url, token_value, "ConflictBarContentDelta").await;

    // Canonical pages MUST still have their canonical content!
    let foo_page = mcp_call(
        &http,
        &mcp_url,
        token_value,
        "expand",
        json!({ "page_id": "markdown/instances/note/foo.md", "raw": true }),
    )
    .await;
    assert!(
        foo_page.to_string().contains("CanonicalFooContentAlpha"),
        "canonical foo.md was overwritten by conflict copy: {foo_page}"
    );
    let bar_page = mcp_call(
        &http,
        &mcp_url,
        token_value,
        "expand",
        json!({ "page_id": "markdown/instances/note/bar.md", "raw": true }),
    )
    .await;
    assert!(
        bar_page.to_string().contains("CanonicalBarContentGamma"),
        "canonical bar.md was overwritten by conflict copy: {bar_page}"
    );

    // Both conflicts must appear in `/readyz` with distinct conflict page_ids.
    let ready: Value = http
        .get(&readyz_url)
        .bearer_auth(token_value)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let conflicts = ready["watch"]["conflicts"].as_array().unwrap();
    let foo_c = conflicts
        .iter()
        .find(|c| c["path"] == "foo.conflict-dev-1.md")
        .expect("foo conflict in readyz");
    assert_ne!(
        foo_c["page_id"].as_str(),
        Some("markdown/instances/note/foo.md")
    );
    let bar_c = conflicts
        .iter()
        .find(|c| c["path"] == "bar.conflict-dev-2.md")
        .expect("bar conflict in readyz");
    assert_ne!(
        bar_c["page_id"].as_str(),
        Some("markdown/instances/note/bar.md")
    );

    booted.handle.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn roadmap_draft_is_not_classified_as_onedrive_conflict() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_dir = root.path().join("OneDrive");
    std::fs::create_dir_all(&sync_dir).unwrap();

    std::fs::write(
        sync_dir.join("roadmap.md"),
        "# Roadmap\n\nRoadmapCanonicalTokenOne.\n",
    )
    .unwrap();
    std::fs::write(
        sync_dir.join("roadmap-draft.md"),
        "# Roadmap Draft\n\nRoadmapDraftTokenTwo.\n",
    )
    .unwrap();

    let token_path = root.path().join("token");
    let token_value = "watch-draft-nonconflict-token";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 80 }}
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);
    let cfg = EscurelConfig::from_source(&source(env)).unwrap();
    let booted = cfg.build().await.unwrap();
    let base = format!("http://{}", booted.handle.local_addr);
    let mcp_url = format!("{base}/w/personal/mcp");
    let readyz_url = format!("{base}/w/personal/readyz");
    let http = reqwest::Client::new();

    wait_for_search_hit(&http, &mcp_url, token_value, "RoadmapCanonicalTokenOne").await;
    wait_for_search_hit(&http, &mcp_url, token_value, "RoadmapDraftTokenTwo").await;

    let ready: Value = http
        .get(&readyz_url)
        .bearer_auth(token_value)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready["watch"]["indexed_files"].as_u64(), Some(2));
    assert_eq!(
        ready["watch"]["conflicts"],
        json!([]),
        "roadmap-draft.md must not be flagged as OneDrive conflict: {ready}"
    );

    booted.handle.shutdown().await;
}

const VAULT_TOKEN: &str = "watch-integrity-token-0123";

/// A running local server over a watched vault.
struct Vault {
    _root: TempDir,
    sync: PathBuf,
    mcp_url: String,
    http: reqwest::Client,
    booted: escurel_server::BootedServer,
}

impl Vault {
    async fn start(debounce_ms: u64) -> Self {
        let root = TempDir::new().unwrap();
        let sync = root.path().join("Vault");
        std::fs::create_dir_all(&sync).unwrap();
        let token_path = root.path().join("token");
        std::fs::write(&token_path, format!("{VAULT_TOKEN}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let cfg_path = root.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = {debounce_ms} }}
"#,
                data = root.path().join("app-data").display(),
                sync = sync.display(),
            ),
        )
        .unwrap();
        let env = env_map(&[
            ("ESCUREL_MODE", "local"),
            ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
            ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
        ]);
        let booted = EscurelConfig::from_source(&source(env))
            .unwrap()
            .build()
            .await
            .unwrap();
        Self {
            mcp_url: format!("http://{}/w/personal/mcp", booted.handle.local_addr),
            http: reqwest::Client::new(),
            _root: root,
            sync,
            booted,
        }
    }

    /// A tool call that may answer `ok: false`.
    async fn call(&self, tool: &str, args: Value) -> Value {
        let body: Value = self
            .http
            .post(&self.mcp_url)
            .bearer_auth(VAULT_TOKEN)
            .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                          "params": {"name": tool, "arguments": args}}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(body.get("error").is_none(), "{tool}: {body}");
        body["result"]["structuredContent"].clone()
    }

    async fn write(&self, id: &str, title: &str) -> Value {
        let r = self
            .call(
                "update_page",
                json!({"page_id": page_of(id), "content": note(id, title)}),
            )
            .await;
        assert_eq!(r["ok"], true, "{r}");
        r
    }

    async fn version(&self, id: &str) -> String {
        self.call("expand", json!({"page_id": page_of(id)})).await["version"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    fn file(&self, id: &str) -> PathBuf {
        self.sync.join(page_of(id))
    }

    async fn hits(&self, query: &str) -> usize {
        self.call("search", json!({"q": query, "k": 10})).await["hits"]
            .as_array()
            .map_or(0, Vec::len)
    }
}

fn page_of(id: &str) -> String {
    format!("markdown/instances/note/{id}.md")
}

fn note(id: &str, title: &str) -> String {
    format!("---\nkind: instance\nskill: note\nid: {id}\ntitle: {title}\n---\n# {title}\n")
}

#[tokio::test]
async fn disk_edit_advances_version_and_old_base_conflicts() {
    let v = Vault::start(80).await;
    let old = v.write("plan", "Firstdraft").await["new_version"].clone();
    std::fs::write(v.file("plan"), note("plan", "Humanedit")).unwrap();
    wait_for_search_hit(&v.http, &v.mcp_url, VAULT_TOKEN, "Humanedit").await;
    for _ in 0..50 {
        if json!(v.version("plan").await) != old {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_ne!(json!(v.version("plan").await), old);

    for strict in [false, true] {
        let r = v
            .call(
                "update_page",
                json!({"page_id": page_of("plan"), "content": note("plan", "Agentedit"),
                       "base_version": old, "require_exact_base": strict}),
            )
            .await;
        assert_eq!(r["issues"][0]["code"], "conflict", "strict={strict}: {r}");
    }
    let d = v
        .call(
            "delete_page",
            json!({"page_id": page_of("plan"), "base_version": old}),
        )
        .await;
    assert_eq!(d["issues"][0]["code"], "conflict", "{d}");
    assert_eq!(
        std::fs::read_to_string(v.file("plan")).unwrap(),
        note("plan", "Humanedit")
    );

    // The version the reader is given now is a valid base again.
    let fresh = v.version("plan").await;
    let r = v
        .call(
            "update_page",
            json!({"page_id": page_of("plan"), "content": note("plan", "Agentedit"),
                   "base_version": fresh, "require_exact_base": true}),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    v.booted.handle.shutdown().await;
}

#[tokio::test]
async fn disk_edit_inside_debounce_window_is_not_overwritten() {
    // A window the watcher cannot close during the test.
    let v = Vault::start(60_000).await;
    let old = v.write("plan", "Firstdraft").await["new_version"].clone();
    std::fs::write(v.file("plan"), note("plan", "Humanedit")).unwrap();
    for (tool, args) in [
        (
            "update_page",
            json!({"page_id": page_of("plan"), "content": note("plan", "Agentedit"),
                               "base_version": old}),
        ),
        (
            "delete_page",
            json!({"page_id": page_of("plan"), "base_version": old}),
        ),
    ] {
        let r = v.call(tool, args).await;
        assert_eq!(r["issues"][0]["code"], "conflict", "{tool}: {r}");
    }
    assert_eq!(
        std::fs::read_to_string(v.file("plan")).unwrap(),
        note("plan", "Humanedit")
    );
    // Refusing twice advanced the version once: a re-read base is accepted.
    let fresh = v.version("plan").await;
    let r = v
        .call(
            "update_page",
            json!({"page_id": page_of("plan"), "content": note("plan", "Agentedit"),
                   "base_version": fresh}),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    v.booted.handle.shutdown().await;
}

#[tokio::test]
async fn promote_after_disk_edit_does_not_clobber() {
    // Once with the edit already ingested, once inside the debounce window.
    for debounce_ms in [80, 60_000] {
        let v = Vault::start(debounce_ms).await;
        v.write("plan", "Firstdraft").await;
        let made = v
            .call(
                "create_draft",
                json!({"target_page_id": page_of("plan"), "content": note("plan", "Drafted"),
                       "base_sha256": sha_hex(&note("plan", "Firstdraft"))}),
            )
            .await;
        assert_eq!(made["ok"], true, "{made}");
        std::fs::write(v.file("plan"), note("plan", "Humanedit")).unwrap();
        if debounce_ms < 1000 {
            wait_for_search_hit(&v.http, &v.mcp_url, VAULT_TOKEN, "Humanedit").await;
        }
        let r = v
            .call(
                "promote_draft",
                json!({"draft_id": made["draft"]["draft_id"]}),
            )
            .await;
        assert_eq!(r["issues"][0]["code"], "conflict", "{debounce_ms}: {r}");
        assert_eq!(
            std::fs::read_to_string(v.file("plan")).unwrap(),
            note("plan", "Humanedit")
        );
        v.booted.handle.shutdown().await;
    }
}

fn sha_hex(s: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

#[tokio::test]
async fn deleting_a_canonical_file_removes_it_from_search() {
    let v = Vault::start(80).await;
    v.write("secret", "Zanzibarplan").await;
    wait_for_search_hit(&v.http, &v.mcp_url, VAULT_TOKEN, "Zanzibarplan").await;
    std::fs::remove_file(v.file("secret")).unwrap();
    wait_for_search_absent(&v.http, &v.mcp_url, VAULT_TOKEN, "Zanzibarplan").await;
    assert!(!v.file("secret").exists(), "a deletion writes nothing back");
    v.booted.handle.shutdown().await;
}

#[tokio::test]
async fn a_canonical_file_deleted_and_recreated_is_kept() {
    let v = Vault::start(150).await;
    v.write("plan", "Firstdraft").await;
    for n in 0..5 {
        std::fs::remove_file(v.file("plan")).unwrap();
        tokio::time::sleep(Duration::from_millis(40 * n)).await;
        std::fs::write(v.file("plan"), note("plan", &format!("Rewritten{n}"))).unwrap();
        wait_for_search_hit(&v.http, &v.mcp_url, VAULT_TOKEN, &format!("Rewritten{n}")).await;
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        std::fs::read_to_string(v.file("plan")).unwrap(),
        note("plan", "Rewritten4")
    );
    assert_eq!(v.hits("Rewritten4").await, 1);
    v.booted.handle.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn live_watcher_ignores_symlinks_out_of_the_folder() {
    let v = Vault::start(80).await;
    let outside = TempDir::new().unwrap();
    std::fs::write(outside.path().join("private.md"), "# P\n\nOutsidersecret\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("private.md"), v.sync.join("linked.md"))
        .unwrap();
    std::os::unix::fs::symlink(outside.path(), v.sync.join("linkeddir")).unwrap();
    // Written after the links: once it is indexed, their events were handled.
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::write(v.sync.join("own.md"), "# Own\n\nInsidersentinel\n").unwrap();
    wait_for_search_hit(&v.http, &v.mcp_url, VAULT_TOKEN, "Insidersentinel").await;
    assert_eq!(v.hits("Outsidersecret").await, 0);
    v.booted.handle.shutdown().await;
}

/// A skill file dropped anywhere in the vault is taken in as the tenant's own page for that skill,
/// so it is never a second declaration at another path.
#[tokio::test]
async fn a_dropped_skill_file_becomes_the_page_under_the_skills_folder() {
    let v = Vault::start(80).await;
    let dir = v.sync.join("markdown/aaa");
    std::fs::create_dir_all(&dir).unwrap();
    let body =
        "---\nkind: skill\nid: lonely\ndescription: Dropped.\n---\n# lonely\n\nDroppedskilltoken\n";
    std::fs::write(dir.join("lonely.md"), body).unwrap();
    let hits = wait_for_search_hit(&v.http, &v.mcp_url, VAULT_TOKEN, "Droppedskilltoken").await;
    let hits = json!(hits).to_string();
    assert!(hits.contains("markdown/skills/lonely.md"), "{hits}");
    assert!(!hits.contains("markdown/aaa/"), "{hits}");
    v.booted.handle.shutdown().await;
}
