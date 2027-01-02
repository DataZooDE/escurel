use super::*;
use escurel_runner_core::Lineage;

fn trigger_with_label(event_id: &str, label: &str) -> Trigger {
    Trigger {
        manual: None,
        is_system: false,
        chat: None,
        agent: None,
        tenant: "acme".to_owned(),
        event_id: event_id.to_owned(),
        label_skill: label.to_owned(),
        instance_page_id: None,
        lineage: Lineage::root(event_id.to_owned()),
        workflow: None,
        content_hash: None,
    }
}

/// The run-kind distinction for the OpenAI-compatible presets: ordinary
/// runs take `…_MODEL` (qwen3.8-flash on alibaba), a workflow step — the
/// runner's long, multi-step kind — takes `…_LONG_MODEL` (qwen3.8-max), a
/// chat run takes `ESCUREL_RUNNER_CHAT_MODEL`, and a skill's own `model:`
/// beats all of them within the allow-list.
#[test]
fn openai_presets_pick_the_model_by_run_kind() {
    let dir = escurel_test_support::private_tempdir().expect("tempdir");
    let key = dir.path().join("key");
    std::fs::write(&key, "sk-test\n").expect("key");
    let key = key.to_str().expect("utf8").to_owned();
    let config = RunnerConfig::from_env_with(|k| match k {
        "ESCUREL_RUNNER_HARNESS" => Some("alibaba".to_owned()),
        "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE" => Some(key.clone()),
        "ESCUREL_RUNNER_HETZNER_API_KEY_FILE" => Some(key.clone()),
        "ESCUREL_RUNNER_CHAT_MODEL" => Some("qwen3.6-flash".to_owned()),
        "ESCUREL_RUNNER_MODEL_ALLOW" => Some("qwen3.7-plus".to_owned()),
        _ => None,
    })
    .expect("config");
    let harness = build_harness_named(&config, "alibaba").expect("alibaba builds");
    assert_eq!(harness.name(), "alibaba");

    let plain = trigger_with_label("01PLAIN", "customer");
    let mut step = trigger_with_label("01STEP", "customer");
    step.workflow = Some(escurel_types::WorkflowProvenance::default());
    let mut chat = trigger_with_label("01CHAT", "customer");
    chat.chat = Some(escurel_runner_core::ChatContext {
        chat_group_id: "g".to_owned(),
        user_msg_id: "m".to_owned(),
        focus: Vec::new(),
        asker: Some("u".to_owned()),
        asker_groups: Vec::new(),
        received_at: std::time::Instant::now(),
    });

    let model = |t: &Trigger, skill: Option<&str>| {
        let (h, m) = select_model(&config, Arc::clone(&harness), skill, t);
        (h.name().to_owned(), m)
    };
    assert_eq!(
        model(&plain, None),
        ("alibaba".into(), Some("qwen3.8-flash".into()))
    );
    assert_eq!(
        model(&step, None),
        ("alibaba".into(), Some("qwen3.8-max".into()))
    );
    assert_eq!(
        model(&chat, None),
        ("alibaba".into(), Some("qwen3.6-flash".into()))
    );
    assert_eq!(
        model(&step, Some("qwen3.7-plus")),
        ("alibaba".into(), Some("qwen3.7-plus".into()))
    );
    // Outside the allow-list a skill's model fails closed.
    assert_eq!(model(&plain, Some("qwen-unknown")).0, "refusing");

    // A preset without a distinct long model runs its ordinary one.
    let hetzner = build_harness_named(&config, "hetzner").expect("hetzner builds");
    let (_, m) = select_model(&config, hetzner, None, &step);
    assert_eq!(m.as_deref(), Some("Qwen3.8-27B"));
    // Gemini has no long model.
    assert_eq!(long_model(&config, "gemini"), None);
}

/// Every name `validate` and the runner's allow-list accept (`KNOWN_HARNESSES`) is a harness
/// this runner can build once configured, and nothing it builds is missing from the list (crew
/// review PR-1, F17): the two lists used to agree only by convention.
#[test]
fn every_known_harness_is_buildable_once_configured() {
    let dir = escurel_test_support::private_tempdir().expect("tempdir");
    let key = dir.path().join("key");
    std::fs::write(&key, "sk-test\n").expect("key");
    let key = key.to_str().expect("utf8").to_owned();
    let config = RunnerConfig::from_env_with(|k| match k {
        "ESCUREL_GEMINI_API_KEY" => Some("g-test".to_owned()),
        "GOOGLE_CLOUD_PROJECT" => Some("p".to_owned()),
        "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE"
        | "ESCUREL_RUNNER_HETZNER_API_KEY_FILE"
        | "ESCUREL_RUNNER_OPENAI_API_KEY_FILE" => Some(key.clone()),
        "ESCUREL_RUNNER_OPENAI_BASE_URL" => Some("http://127.0.0.1:1/v1".to_owned()),
        "ESCUREL_RUNNER_OPENAI_MODEL" => Some("m".to_owned()),
        _ => None,
    })
    .expect("config");
    for name in escurel_types::harness::KNOWN_HARNESSES {
        assert!(
            build_harness_named(&config, name).is_some(),
            "`{name}` is a known harness the runner cannot build"
        );
    }
    for unknown in ["openai", "gpt", ""] {
        assert!(
            !escurel_types::harness::is_known_harness(unknown)
                && build_harness_named(&config, unknown).is_none(),
            "`{unknown}`"
        );
    }
}

/// A preset with no key file cannot be built; the run fails closed.
#[test]
fn an_openai_preset_without_a_key_file_is_not_buildable() {
    let config = RunnerConfig::from_env_with(|_| None).expect("config");
    let err = build_openai(&config, OpenAiPreset::Alibaba).expect_err("no key");
    assert!(
        err.to_string()
            .contains("ESCUREL_RUNNER_ALIBABA_API_KEY_FILE is not set"),
        "{err}"
    );
    assert!(build_harness_named(&config, "openai-compatible").is_none());
}

#[test]
fn routing_precedence_for_harness_model_allow_and_thinking() {
    use escurel_types::runtime::ThinkingLevel;

    let dir = escurel_test_support::private_tempdir().expect("tempdir");
    let key = dir.path().join("key");
    std::fs::write(&key, "sk-test\n").expect("key");
    let key = key.to_str().expect("utf8").to_owned();

    // 1. Harness precedence: workflow > manual > agent > skill > default,
    // even when workflow names the runner's default harness.
    let config = RunnerConfig::from_env_with(|k| match k {
        "ESCUREL_RUNNER_HARNESS" => Some("echo".to_owned()),
        "ESCUREL_RUNNER_HARNESS_ALLOW" => {
            Some("echo,claude,codex,agy,gemini,alibaba,muse".to_owned())
        }
        "ESCUREL_GEMINI_API_KEY" => Some("g-test".to_owned()),
        "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE" => Some(key.clone()),
        "ESCUREL_RUNNER_CLAUDE_MODEL" => Some("claude-sonnet-4-6".to_owned()),
        "ESCUREL_RUNNER_THINKING" => Some("medium".to_owned()),
        _ => None,
    })
    .expect("config");
    let default = build_harness(&config);

    let mut wf_trigger = trigger_with_label("evt-wf", "note");
    wf_trigger.workflow = Some(escurel_types::WorkflowProvenance {
        harness: "echo".to_owned(),
        ..Default::default()
    });
    wf_trigger.manual = Some(escurel_runner_core::ManualStart {
        harness: Some("claude".to_owned()),
        model: None,
        thinking: None,
        mode: "run".to_owned(),
        requested_by: Some("alice".to_owned()),
        approved_plan_run_id: None,
    });
    assert_eq!(
        resolve_harness(&config, &default, &wf_trigger, Some("codex")).name(),
        "echo",
        "workflow.harness beats manual and skill even when it equals default"
    );

    let mut manual_trigger = trigger_with_label("evt-man", "note");
    manual_trigger.manual = Some(escurel_runner_core::ManualStart {
        harness: Some("claude".to_owned()),
        model: None,
        thinking: None,
        mode: "run".to_owned(),
        requested_by: Some("alice".to_owned()),
        approved_plan_run_id: None,
    });
    assert_eq!(
        resolve_harness(&config, &default, &manual_trigger, Some("codex")).name(),
        "claude",
        "manual.harness beats agent/skill harness"
    );
    let plain = trigger_with_label("evt-plain", "note");
    assert_eq!(
        resolve_harness(&config, &default, &plain, Some("codex")).name(),
        "codex",
        "agent/skill harness beats runner default"
    );
    assert_eq!(
        resolve_harness(&config, &default, &plain, None).name(),
        "echo",
        "runner default wins when nothing overrides"
    );

    // 2. Model precedence & uniform ESCUREL_RUNNER_MODEL_ALLOW enforcement:
    // default model_allow is empty (fail-closed) for manual, agent, and skill models,
    // while the runner's own configured model is allowed.
    let claude = build_harness_named(&config, "claude").expect("claude");
    let (h, m) = select_model(&config, Arc::clone(&claude), None, &plain);
    assert_eq!(
        (h.name(), m.as_deref()),
        ("claude", Some("claude-sonnet-4-6"))
    );
    let (h, m) = select_model(
        &config,
        Arc::clone(&claude),
        Some("claude-sonnet-4-6"),
        &plain,
    );
    assert_eq!(
        (h.name(), m.as_deref()),
        ("claude", Some("claude-sonnet-4-6")),
        "matching the runner's own configured model needs no allow-list entry"
    );
    // Empty model_allow refuses both skill/agent model and manual.model.
    let (h, _) = select_model(
        &config,
        Arc::clone(&claude),
        Some("claude-opus-4-6"),
        &plain,
    );
    assert_eq!(h.name(), "refusing");
    let mut manual_model_trigger = trigger_with_label("evt-man-model", "note");
    manual_model_trigger.manual = Some(escurel_runner_core::ManualStart {
        harness: Some("claude".to_owned()),
        model: Some("claude-opus-4-6".to_owned()),
        thinking: None,
        mode: "run".to_owned(),
        requested_by: Some("alice".to_owned()),
        approved_plan_run_id: None,
    });
    let (h, _) = select_model(
        &config,
        Arc::clone(&claude),
        Some("claude-sonnet-4-6"),
        &manual_model_trigger,
    );
    assert_eq!(
        h.name(),
        "refusing",
        "manual.model beats configured/skill model and fails closed when disallowed"
    );

    // Wildcard ESCUREL_RUNNER_MODEL_ALLOW=* permits manual, agent, and skill models,
    // with manual.model taking precedence over agent/skill model.
    let mut wildcard_cfg = config.clone();
    wildcard_cfg.model_allow = vec!["*".to_owned()];
    let (h, m) = select_model(
        &wildcard_cfg,
        Arc::clone(&claude),
        Some("claude-haiku-4-5"),
        &manual_model_trigger,
    );
    assert_eq!(
        (h.name(), m.as_deref()),
        ("claude", Some("claude-opus-4-6")),
        "manual.model beats skill/agent model under wildcard allow"
    );
    // Even with wildcard allow, a harness without a model slot (echo) fails closed.
    let (h, m) = select_model(
        &wildcard_cfg,
        Arc::clone(&default),
        None,
        &manual_model_trigger,
    );
    assert_eq!((h.name(), m), ("refusing", None));

    // 3. Thinking precedence: manual > agent > skill > ESCUREL_RUNNER_THINKING > CLI default.
    let mut t_manual = trigger_with_label("evt-t", "note");
    t_manual.manual = Some(escurel_runner_core::ManualStart {
        harness: None,
        model: None,
        thinking: Some(ThinkingLevel::Max),
        mode: "run".to_owned(),
        requested_by: Some("alice".to_owned()),
        approved_plan_run_id: None,
    });
    assert_eq!(
        resolve_explicit_thinking(
            &t_manual,
            Some(ThinkingLevel::High),
            Some(ThinkingLevel::Low)
        ),
        Some(ThinkingLevel::Max)
    );
    assert_eq!(
        resolve_explicit_thinking(&plain, Some(ThinkingLevel::High), Some(ThinkingLevel::Low)),
        Some(ThinkingLevel::High)
    );
    assert_eq!(
        resolve_explicit_thinking(&plain, None, Some(ThinkingLevel::Low)),
        Some(ThinkingLevel::Low)
    );
    assert_eq!(resolve_explicit_thinking(&plain, None, None), None);

    // Thinking-capable harness applies runner default when explicit is None and apply_runner_default=true,
    // and preserves None when apply_runner_default=false (retained policy retry).
    let (h, t) = select_thinking(
        &wildcard_cfg,
        Arc::clone(&claude),
        Some("claude-opus-4-6"),
        None,
        true,
    );
    assert_eq!((h.name(), t), ("claude", Some(ThinkingLevel::Medium)));
    let (h, t) = select_thinking(
        &wildcard_cfg,
        Arc::clone(&claude),
        Some("claude-opus-4-6"),
        None,
        false,
    );
    assert_eq!((h.name(), t), ("claude", None));

    // Non-thinking harnesses (echo, muse, delegate) ignore ESCUREL_RUNNER_THINKING default
    // and fail closed via RefusingHarness::thinking_unsupported on explicit override.
    for name in ["echo", "muse", escurel_runner_core::DELEGATE_HARNESS] {
        let h = build_harness_named(&wildcard_cfg, name).expect(name);
        let (out_h, out_t) = select_thinking(&wildcard_cfg, Arc::clone(&h), None, None, true);
        assert_eq!(
            (out_h.name(), out_t),
            (name, None),
            "{name} ignores runner default thinking"
        );
        let (refused, out_t) =
            select_thinking(&wildcard_cfg, h, None, Some(ThinkingLevel::High), true);
        assert_eq!(
            (refused.name(), out_t),
            ("refusing", None),
            "{name} refuses explicit thinking override"
        );
    }

    // Gemini with an older model ignores runner default thinking, but passes an explicit
    // override through so GeminiHarness fails closed with HarnessError::Unsupported.
    let gemini = build_harness_named(&wildcard_cfg, "gemini").expect("gemini");
    let (h, t) = select_thinking(
        &wildcard_cfg,
        Arc::clone(&gemini),
        Some("gemini-2.0-flash"),
        None,
        true,
    );
    assert_eq!((h.name(), t), ("gemini", None));
    let (h, t) = select_thinking(
        &wildcard_cfg,
        gemini,
        Some("gemini-2.0-flash"),
        Some(ThinkingLevel::High),
        true,
    );
    assert_eq!((h.name(), t), ("gemini", Some(ThinkingLevel::High)));

    // 4. harness_spec advertises default_model and thinking_levels accurately.
    let spec_claude = harness_spec(&config, "claude".to_owned());
    assert_eq!(
        spec_claude.default_model.as_deref(),
        Some("claude-sonnet-4-6")
    );
    assert_eq!(spec_claude.thinking_levels, ThinkingLevel::ALL);
    let spec_alibaba = harness_spec(&config, "alibaba".to_owned());
    assert_eq!(spec_alibaba.default_model.as_deref(), Some("qwen3.8-flash"));
    assert_eq!(
        spec_alibaba.thinking_levels,
        vec![
            ThinkingLevel::Low,
            ThinkingLevel::Medium,
            ThinkingLevel::High
        ]
    );
    let spec_echo = harness_spec(&config, "echo".to_owned());
    assert_eq!(spec_echo.default_model, None);
    assert!(spec_echo.thinking_levels.is_empty());
}

#[tokio::test]
async fn connect_now_reuses_pooled_keep_alive_socket_across_ticks_and_token_swaps() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn read_req(sock: &mut tokio::net::TcpStream) -> Option<String> {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        let header_end = loop {
            let n = sock.read(&mut tmp).await.ok()?;
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
        let content_length: usize = header_str
            .lines()
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                k.eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while buf.len() < header_end + content_length {
            let n = sock.read(&mut tmp).await.ok()?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        Some(String::from_utf8_lossy(&buf[..header_end + content_length]).into_owned())
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let conns = Arc::new(AtomicUsize::new(0));
    let auths = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));

    let conns_task = Arc::clone(&conns);
    let auths_task = Arc::clone(&auths);
    let srv = tokio::spawn(async move {
        let mut served = 0usize;
        while served < 2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            conns_task.fetch_add(1, Ordering::SeqCst);
            while served < 2 {
                let Some(raw) = read_req(&mut sock).await else {
                    break;
                };
                let auth = raw
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("authorization")
                            .then(|| v.trim().to_owned())
                    })
                    .unwrap_or_default();
                auths_task.lock().await.push(auth);
                served += 1;
                let body = format!(
                    r#"{{"jsonrpc":"2.0","id":{served},"result":{{"subject":"runner","tenant":"acme","is_admin":true,"roles":[]}}}}"#
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        }
    });

    let url = format!("http://{addr}");
    let ts1 = escurel_runner_core::TokenSource::Static("tick-token-1".to_owned());
    let c1 = connect_now(&url, &ts1).await.expect("tick 1 client");
    assert_eq!(c1.whoami().await.unwrap().subject, "runner");

    let ts2 = escurel_runner_core::TokenSource::Static("tick-token-2".to_owned());
    let c2 = connect_now(&url, &ts2).await.expect("tick 2 client");
    assert_eq!(c2.whoami().await.unwrap().subject, "runner");

    srv.await.unwrap();
    assert_eq!(
        conns.load(Ordering::SeqCst),
        1,
        "connect_now must reuse the pooled keep-alive TCP connection across ticks/token swaps"
    );
    assert_eq!(
        *auths.lock().await,
        vec!["Bearer tick-token-1", "Bearer tick-token-2"]
    );
}
