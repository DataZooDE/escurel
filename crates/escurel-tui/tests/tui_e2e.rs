//! End-to-end tests for `escurel-tui` against a real gateway.
//!
//! No mocks: each test spawns a real `EscurelProcess`, seeds the canonical
//! customer/acme/initech corpus, mints an Agent token, drives [`DataSource`] +
//! [`App`] state transitions directly (no TTY), renders to a [`TestBackend`]
//! after each step, and asserts the rendered text. Mirrors the spawn/seed
//! pattern in `crates/escurel-cli/tests/cli_e2e.rs`.

use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent};
use escurel_client::{AssignEventRequest, CaptureEventRequest, SecretString, UpdatePageRequest};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use escurel_tui::{App, DataRequest, DataSource, Screen, WorkspaceTarget};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

const TENANT: &str = "acme";

const CUSTOMER_SKILL: &str = "---\n\
kind: skill\n\
id: customer\n\
description: A buying organisation.\n\
required_frontmatter: [id, name]\n\
optional_frontmatter: [tier]\n\
---\n\
# customer\n";

const ACME_INSTANCE: &str = "---\n\
kind: instance\n\
skill: customer\n\
id: acme\n\
name: Acme Corp\n\
tier: gold\n\
---\n\
# Acme Corp\n\nKey account. See [[customer::initech]].\n";

const INITECH_INSTANCE: &str = "---\n\
kind: instance\n\
skill: customer\n\
id: initech\n\
name: Initech\n\
---\n\
# Initech\n";

const ACME_PAGE_ID: &str = "markdown/instances/customer/acme.md";

async fn spawn_seeded() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("customer", CUSTOMER_SKILL)
                .instance("customer", "acme", ACME_INSTANCE)
                .instance("customer", "initech", INITECH_INSTANCE)
                .done(),
        ),
        config_overrides: ConfigOverrides::default(),
    })
    .await
}

async fn connect(process: &EscurelProcess) -> DataSource {
    let token = SecretString::from(process.mint_token(TENANT, Role::Agent));
    DataSource::connect(process.base_url(), token)
        .await
        .expect("connect data source")
}

/// Render `app` to a 120x40 `TestBackend` and return the buffer as a string.
fn render_to_string(app: &App) -> String {
    let backend = TestBackend::new(120, 40);
    let mut terminal = Terminal::new(backend).expect("test terminal");
    terminal.draw(|f| app.render(f)).expect("draw");
    let buffer = terminal.backend().buffer().clone();
    let area = *buffer.area();
    let mut out = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            out.push_str(buffer[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

/// Load `req` through the data source into `app`, panicking on RPC error.
async fn load(source: &DataSource, app: &mut App, req: DataRequest) {
    let data = source.fetch(&req).await.expect("fetch");
    app.set_data(data);
}

fn enter() -> crossterm::event::KeyEvent {
    crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Enter)
}

/// Render the screen `screen` of `source` after loading it, returning the text.
async fn render_screen(source: &DataSource, screen: Screen) -> String {
    let mut app = App::with_screen(screen);
    let req = app.current_request();
    load(source, &mut app, req).await;
    render_to_string(&app)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn navigation_flow_renders_corpus() {
    let process = spawn_seeded().await;
    let source = connect(&process).await;

    let mut app = App::new();

    // 1. Skills screen -> contains "customer".
    let req = app.current_request();
    load(&source, &mut app, req).await;
    let skills_view = render_to_string(&app);
    assert!(
        skills_view.contains("customer"),
        "skills view should list the customer skill:\n{skills_view}"
    );

    // 2. Drill into the customer skill -> instances contains "acme". The
    // auto-shipped system skills are `escurel-*` and sort after it.
    assert_eq!(app.current(), &Screen::Skills);
    let req = app
        .on_key(enter())
        .expect("drill into customer should request instances");
    assert_eq!(req, DataRequest::Instances("customer".to_string()));
    load(&source, &mut app, req).await;
    let instances_view = render_to_string(&app);
    assert!(
        instances_view.contains("acme"),
        "instances view should list acme:\n{instances_view}"
    );

    // 3. Drill into the acme instance -> entity shows "Acme" and the outgoing
    //    wikilink to initech (the body links [[customer::initech]]).
    let req = app
        .on_key(enter())
        .expect("drill into acme should request entity");
    assert!(matches!(req, DataRequest::Entity(_)));
    load(&source, &mut app, req).await;
    let entity_view = render_to_string(&app);
    assert!(
        entity_view.contains("Acme"),
        "entity view should show the Acme title/body:\n{entity_view}"
    );
    assert!(
        entity_view.contains("initech"),
        "entity view should show the outgoing link to initech:\n{entity_view}"
    );

    process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inbox_then_assign_renders_event_in_events() {
    let process = spawn_seeded().await;
    let source = connect(&process).await;

    // Capture an event via the real client. A captured event lands in the
    // global inbox (status "inbox") until it is explicitly assigned.
    let stored = source
        .client()
        .await
        .capture_event(CaptureEventRequest {
            source: "manual".to_string(),
            mime: "text/plain".to_string(),
            label_skill: "note".to_string(),
            title: "Renewal call".to_string(),
            body: "Discussed contract renewal.".to_string(),
            ..Default::default()
        })
        .await
        .expect("capture event");

    // Inbox screen render shows the captured event title.
    let inbox_view = render_screen(&source, Screen::Inbox).await;
    assert!(
        inbox_view.contains("Renewal call"),
        "inbox view should show the captured event title:\n{inbox_view}"
    );

    // Assign the event to the acme instance -> it becomes "processed" and
    // surfaces in that instance's Events history.
    source
        .client()
        .await
        .assign_event(AssignEventRequest {
            event_id: stored.event_id.clone(),
            instance_page_id: ACME_PAGE_ID.to_string(),
        })
        .await
        .expect("assign event");

    let events_view = render_screen(
        &source,
        Screen::Events {
            instance: ACME_PAGE_ID.to_string(),
        },
    )
    .await;
    assert!(
        events_view.contains("Renewal call"),
        "events view should show the assigned event title:\n{events_view}"
    );

    process.shutdown().await;
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::from(code)
}

async fn type_text(app: &mut App, text: &str) {
    for ch in text.chars() {
        assert!(app.on_key(key(KeyCode::Char(ch))).is_none());
    }
}

async fn spawn_with_fts(tenant: &str, skill_id: &str, skill_md: &str) -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(tenant)
                .skill(skill_id, skill_md)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            fts_refresh: Some(Duration::from_millis(200)),
            ..Default::default()
        },
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn health_header_search_s_and_conflicts_c_against_real_gateway() {
    let process = spawn_with_fts(TENANT, "customer", CUSTOMER_SKILL).await;
    let token = SecretString::from(process.mint_token(TENANT, Role::Agent));
    let source = DataSource::connect(process.base_url(), token)
        .await
        .expect("connect data source");

    // Seed normal instances and a surfaced `.conflict-` page via real update_page RPC.
    source
        .client()
        .await
        .update_page(UpdatePageRequest {
            page_id: "markdown/instances/customer/acme.md".into(),
            content: ACME_INSTANCE.into(),
            ..Default::default()
        })
        .await
        .expect("seed acme");
    source
        .client()
        .await
        .update_page(UpdatePageRequest {
            page_id: "markdown/instances/customer/acme.conflict-macbook-20261219.md".into(),
            content: "---\nkind: instance\nskill: customer\nid: acme.conflict-macbook-20261219\nname: Acme Conflict Copy\n---\n# Acme Conflict Copy\n\nConcurrent edit requiring review.\n".into(),
            ..Default::default()
        })
        .await
        .expect("seed conflict page");

    let mut app = App::new();
    let health = source.refresh_health().await.expect("refresh health");
    app.set_health(health);
    let init_req = app.current_request();
    load(&source, &mut app, init_req).await;
    app.set_health(source.health().await);

    // 1. Live health header shows server/mode (from /readyz) and conflict count badge.
    let header_view = render_to_string(&app);
    assert!(
        header_view.contains("mode:hybrid"),
        "health header must show retrieval mode from /readyz:\n{header_view}"
    );
    assert!(
        header_view.contains("conflicts:1"),
        "health header must show conflict count badge:\n{header_view}"
    );

    // 2. Press `c` -> opens Conflicts view listing `.conflict-` pages; Enter opens entity.
    let conflict_req = app
        .on_key(key(KeyCode::Char('c')))
        .expect("c should request Conflicts");
    assert_eq!(conflict_req, DataRequest::Conflicts);
    load(&source, &mut app, conflict_req).await;
    let conflicts_view = render_to_string(&app);
    assert!(
        conflicts_view.contains("acme.conflict-macbook-20261219"),
        "conflicts view should list conflict page:\n{conflicts_view}"
    );

    let entity_req = app
        .on_key(enter())
        .expect("Enter on conflict row should open Entity");
    load(&source, &mut app, entity_req).await;
    let conflict_entity = render_to_string(&app);
    assert!(
        conflict_entity.contains("Acme Conflict Copy"),
        "entity view should render conflict page body:\n{conflict_entity}"
    );

    // Go back twice to Skills.
    let back1 = app.on_key(key(KeyCode::Esc)).expect("back to conflicts");
    load(&source, &mut app, back1).await;
    let back2 = app.on_key(key(KeyCode::Esc)).expect("back to skills");
    load(&source, &mut app, back2).await;

    // 3. Wait for FTS refresh, then press `s` -> type query -> Enter -> real search hits!
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(app.on_key(key(KeyCode::Char('s'))).is_none());
        type_text(&mut app, "Initech").await;
        // Wait: Acme Corp mentions [[customer::initech]], search for "Key account"
        assert!(app.on_key(key(KeyCode::Esc)).is_none());
        assert!(app.on_key(key(KeyCode::Char('s'))).is_none());
        type_text(&mut app, "Key account").await;
        let search_req = app
            .on_key(enter())
            .expect("Enter in search mode should emit Search DataRequest");
        assert_eq!(search_req, DataRequest::Search("Key account".to_string()));
        load(&source, &mut app, search_req).await;
        let search_view = render_to_string(&app);
        if search_view.contains("customer/acme.md") {
            // Drill into search hit!
            let hit_req = app
                .on_key(enter())
                .expect("Enter on search hit should open Entity");
            load(&source, &mut app, hit_req).await;
            let hit_entity = render_to_string(&app);
            assert!(
                hit_entity.contains("Acme Corp"),
                "drilling into search hit should render Acme Corp:\n{hit_entity}"
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "hybrid search via `s` did not find acme within timeout:\n{search_view}"
        );
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_switcher_w_switches_between_real_workspaces() {
    const PERSONAL_SKILL: &str =
        "---\nkind: skill\nid: journal\ndescription: Personal journal entries.\n---\n# journal\n";
    const TEAM_SKILL: &str =
        "---\nkind: skill\nid: roadmap\ndescription: Acme team roadmap.\n---\n# roadmap\n";

    let personal = spawn_with_fts("personal", "journal", PERSONAL_SKILL).await;
    let team = spawn_with_fts("acme-team", "roadmap", TEAM_SKILL).await;

    let personal_tok = SecretString::from(personal.mint_token("personal", Role::Agent));
    let team_tok = SecretString::from(team.mint_token("acme-team", Role::Agent));

    let source = DataSource::connect_workspaces(
        vec![
            WorkspaceTarget {
                name: "personal".to_string(),
                endpoint: personal.base_url().to_string(),
                token: personal_tok,
            },
            WorkspaceTarget {
                name: "acme-team".to_string(),
                endpoint: team.base_url().to_string(),
                token: team_tok,
            },
        ],
        "personal",
    )
    .await
    .expect("connect workspaces");

    let mut app = App::new();
    app.set_health(source.refresh_health().await.expect("refresh health"));
    let req = app.current_request();
    load(&source, &mut app, req).await;
    app.set_health(source.health().await);

    let initial_view = render_to_string(&app);
    assert!(
        initial_view.contains("ws:personal"),
        "initial header should show active workspace personal:\n{initial_view}"
    );
    assert!(
        initial_view.contains("journal"),
        "initial skills view should show personal skill `journal`:\n{initial_view}"
    );

    // Press `w` to open workspace switcher modal, move down to `acme-team`, press Enter.
    assert!(app.on_key(key(KeyCode::Char('w'))).is_none());
    let picker_view = render_to_string(&app);
    assert!(
        picker_view.contains("acme-team"),
        "workspace switcher modal should list acme-team:\n{picker_view}"
    );

    assert!(app.on_key(key(KeyCode::Down)).is_none());
    let switch_req = app
        .on_key(enter())
        .expect("Enter in workspace picker should emit SwitchWorkspace");
    assert_eq!(
        switch_req,
        DataRequest::SwitchWorkspace("acme-team".to_string())
    );
    load(&source, &mut app, switch_req).await;
    app.set_health(source.health().await);

    let switched_view = render_to_string(&app);
    assert!(
        switched_view.contains("ws:acme-team"),
        "header after switch should show ws:acme-team:\n{switched_view}"
    );
    assert!(
        switched_view.contains("roadmap"),
        "skills view after switch should show team skill `roadmap`:\n{switched_view}"
    );

    // Verify DataSource::client() follows the active switched workspace (no stale initial_client).
    let active_skills = source
        .client()
        .await
        .list_skills(Default::default())
        .await
        .expect("list_skills on active switched client");
    assert!(
        active_skills.skills.iter().any(|s| s.id == "roadmap"),
        "DataSource::client() must point to switched workspace acme-team"
    );

    personal.shutdown().await;
    team.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn readyz_watch_only_conflict_renders_and_drills_without_calling_expand() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let process = spawn_seeded().await;
    let token_str = process.mint_token(TENANT, Role::Agent);
    let backend_url = process.base_url().to_owned();

    // Local HTTP facade serving real `/readyz` `WatchStatus` + `WatchConflict` JSON shape
    // and forwarding `/mcp` to the real `EscurelProcess`.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let readyz_json = serde_json::json!({
        "ready": true,
        "workspace": TENANT,
        "components": {
            "semantic_search": true,
            "embedding_provider": "openai"
        },
        "watch": {
            "path": "/Users/alice/OneDrive/KB",
            "indexed_files": 2,
            "last_sync_at": "2026-12-19T12:00:00Z",
            "conflicts": [
                {
                    "path": "notes/budget-MacBook.md",
                    "base_path": "notes/budget.md",
                    "kind": "onedrive",
                    "detected_at": "2026-12-19T12:00:00Z"
                }
            ],
            "errors": []
        }
    })
    .to_string();

    let server_task = tokio::spawn(async move {
        let http = reqwest::Client::new();
        while let Ok((mut sock, _)) = listener.accept().await {
            let http = http.clone();
            let backend_url = backend_url.clone();
            let readyz_json = readyz_json.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                let n = match sock.read(&mut buf).await {
                    Ok(n) if n > 0 => n,
                    _ => return,
                };
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let first_line = req_str.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("/");
                if path == "/readyz" {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                        readyz_json.len(),
                        readyz_json
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    return;
                }
                if method == "GET" {
                    let _ = sock
                        .write_all(b"HTTP/1.1 405 Method Not Allowed\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                        .await;
                    return;
                }
                if let Some(body_idx) = req_str.find("\r\n\r\n") {
                    let headers_part = &req_str[..body_idx];
                    let body = req_str[body_idx + 4..].to_owned();
                    let mut req_builder = http.post(format!("{backend_url}{path}"));
                    for line in headers_part.lines().skip(1) {
                        if let Some((k, v)) = line.split_once(':') {
                            let kl = k.trim().to_ascii_lowercase();
                            if kl == "authorization" || kl == "content-type" || kl == "accept" {
                                req_builder = req_builder.header(k.trim(), v.trim());
                            }
                        }
                    }
                    if let Ok(up) = req_builder.body(body).send().await {
                        let status = up.status().as_u16();
                        let ctype = up
                            .headers()
                            .get("content-type")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("application/json")
                            .to_owned();
                        let bytes = up.bytes().await.unwrap_or_default();
                        let head = format!(
                            "HTTP/1.1 {status} OK\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                            bytes.len()
                        );
                        let _ = sock.write_all(head.as_bytes()).await;
                        let _ = sock.write_all(&bytes).await;
                    }
                }
            });
        }
    });

    let source = DataSource::connect(&format!("http://{addr}"), SecretString::from(token_str))
        .await
        .expect("connect through readyz facade");
    let mut app = App::new();
    app.set_health(source.health().await);

    let conflict_req = app
        .on_key(key(KeyCode::Char('c')))
        .expect("c opens Conflicts");
    load(&source, &mut app, conflict_req).await;
    let conflicts_view = render_to_string(&app);
    assert!(
        conflicts_view.contains("/Users/alice/OneDrive/KB/notes/budget-MacBook.md"),
        "conflicts view must display resolved watch path:\n{conflicts_view}"
    );
    assert!(
        conflicts_view.contains("[onedrive]"),
        "conflicts view must display real kind:\n{conflicts_view}"
    );

    // Enter on watch-only conflict must NOT emit DataRequest::Entity (no expand(<filepath>) RPC!).
    assert!(
        app.on_key(enter()).is_none(),
        "Enter on watch-only conflict must open local detail view without RPC"
    );
    let detail_view = render_to_string(&app);
    assert!(
        detail_view.contains("budget-MacBook.md"),
        "detail view must display conflict local_path:\n{detail_view}"
    );
    assert!(
        detail_view.contains("/Users/alice/OneDrive/KB/notes/budget.md"),
        "detail view must display resolved base_path:\n{detail_view}"
    );

    // Ctrl-C quits cleanly from detail view too.
    assert!(
        app.on_key(KeyEvent::new(
            KeyCode::Char('c'),
            crossterm::event::KeyModifiers::CONTROL
        ))
        .is_none()
    );
    assert!(app.should_quit());

    server_task.abort();
    process.shutdown().await;
}
