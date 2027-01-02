//! Property-based security boundary tests (`proptest`) covering untrusted
//! inputs across Escurel's security boundaries (P3-7):
//! 1. `v=3` Shared Pairing URI parser (`datazoo_link_core`)
//! 2. HTML/GFM export & drawing-only SVG sanitizer (`escurel_index::viz_export` + `viz::validate_safe_svg`)
//! 3. Markdown YAML frontmatter & deterministic ACL parser (`escurel_md` + `escurel_index::acl`)
//! 4. `NetGuard` / SSRF egress IP classifier & loopback/proxy URL parsers (`escurel_server::egress` + `escurel_net` + `datazoo_link_node`)

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use datazoo_link_core::{
    MAX_PAIRING_LINK_V3_BYTES, PAIRING_LINK_V3_VERSION, PairingLinkV3ErrorKind,
    PairingLinkV3Options, PairingPurpose, b64url_encode, extract_pairing_link_from_text,
    format_pairing_string, is_loopback_host, looks_like_pairing_link, parse_pairing_link_v3,
    parse_pairing_string, parse_url, trim_wrapping_chat_punctuation, url_encode,
};
use datazoo_link_node::{parse_proxy_url, proxy_bypass};
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::viz::{RenderedVizBlock, VizTheme, validate_safe_svg};
use escurel_index::viz_export::{export_page_html, export_page_markdown};
use escurel_index::{
    AclCaller, Indexer, Migrator, is_page_chat, page_chat_page_id, parse_fields, write_groups,
};
use escurel_local::{NetworkProxyMode, NetworkProxySection};
use escurel_net::{
    ProxyConfig, ProxyMode, ProxyRoute, build_proxy_config_with_provider,
    is_loopback_host_extended, make_effective_proxy_resolver, validate_persistable_proxy_url,
};
use escurel_server::egress::{Egress, EgressError, EgressPolicy, is_public_ip};
use escurel_storage::{FsStore, LaneStore};
use proptest::prelude::*;
use serde_json::{Value, json};
use tempfile::TempDir;

const MAX_JS_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

fn cfg() -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(256);
    ProptestConfig {
        cases,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

// ---------------------------------------------------------------------------
// Shared async runtime + in-memory DuckDB Indexer fixture for ACL properties
// ---------------------------------------------------------------------------

struct AclHarness {
    rt: tokio::runtime::Runtime,
    indexer: Indexer,
    skills: Vec<escurel_index::SkillInfo>,
    _store_dir: TempDir,
}

fn acl_harness() -> &'static AclHarness {
    static HARNESS: OnceLock<AclHarness> = OnceLock::new();
    HARNESS.get_or_init(|| {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let store_dir = TempDir::new().expect("tempdir in TMPDIR");
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let conn = Connection::open_in_memory().expect("in-memory duckdb");
        Migrator::up(&conn).expect("migrate schema");
        let indexer = Indexer::new(store, embedder, conn, "acme").expect("indexer");

        let skills = rt.block_on(async {
            // Owner-private skill
            indexer
                .update_page(
                    "markdown/skills/secret_note/SKILL.md",
                    "---\nkind: skill\nid: secret_note\ndescription: Private owner notes\nvisibility: owner\nowner_field: owner\n---\n\n# Secret Note\n",
                )
                .await
                .expect("seed secret_note skill");

            // Group-restricted skill
            indexer
                .update_page(
                    "markdown/skills/finance/SKILL.md",
                    "---\nkind: skill\nid: finance\ndescription: Team finance records\nacl:\n  read: [team-finance]\n  create: [team-finance]\n  update: [team-finance]\n---\n\n# Finance\n",
                )
                .await
                .expect("seed finance skill");

            // Seed one private instance owned by alice
            indexer
                .update_page(
                    "markdown/instances/secret_note/alice-1.md",
                    "---\nkind: instance\nskill: secret_note\nid: alice-1\nowner: alice\n---\n\nTop secret.\n",
                )
                .await
                .expect("seed alice secret_note");

            indexer.list_skills().await.expect("list seeded skills")
        });

        AclHarness {
            rt,
            indexer,
            skills,
            _store_dir: store_dir,
        }
    })
}

// ---------------------------------------------------------------------------
// 1. `v=3` Shared Pairing URI Parser (`datazoo_link_core`)
// ---------------------------------------------------------------------------

fn arb_dns_host() -> impl Strategy<Value = String> {
    prop::collection::vec("[a-zA-Z0-9]([a-zA-Z0-9-]{0,10}[a-zA-Z0-9])?", 1..=3)
        .prop_map(|labels| labels.join("."))
        .prop_filter("not all-numeric DNS labels", |h| {
            !h.split('.')
                .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn arb_v3_host() -> impl Strategy<Value = String> {
    prop_oneof![
        arb_dns_host(),
        any::<[u8; 4]>().prop_map(|[a, b, c, d]| format!("{a}.{b}.{c}.{d}")),
        Just("[::1]".to_owned()),
        Just("[2001:db8::1]".to_owned()),
    ]
}

#[derive(Debug, Clone)]
struct V3LinkSpec {
    purpose: PairingPurpose,
    host: String,
    port: Option<u16>,
    id: String,
    claim_code: String,
    secret_raw: Vec<u8>,
    pin_bytes: [u8; 32],
    exp: u64,
    ws: Option<String>,
    name: Option<String>,
}

fn arb_valid_v3_spec() -> impl Strategy<Value = V3LinkSpec> {
    (
        prop_oneof![
            Just(PairingPurpose::EscurelNode),
            Just(PairingPurpose::EscurelCompanion),
        ],
        arb_v3_host(),
        prop::option::of(1u16..=65535),
        "[a-zA-Z0-9._:-]{1,32}",
        "[a-zA-Z0-9_-]{4,24}",
        prop::collection::vec(any::<u8>(), 16..=32),
        prop::array::uniform32(any::<u8>()),
        1u64..=MAX_JS_SAFE_INTEGER,
        prop::option::of("[a-zA-Z0-9_-]{1,32}"),
        prop::option::of("[a-zA-Z0-9 _.-]{1,32}"),
    )
        .prop_map(
            |(purpose, host, port, id, claim_code, secret_raw, pin_bytes, exp, ws, name)| {
                V3LinkSpec {
                    purpose,
                    host,
                    port,
                    id,
                    claim_code,
                    secret_raw,
                    pin_bytes,
                    exp,
                    ws,
                    name,
                }
            },
        )
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn build_v3_uri(scheme: &str, spec: &V3LinkSpec, code: &str) -> String {
    let authority = match spec.port {
        Some(p) => format!("{}:{p}", spec.host),
        None => spec.host.clone(),
    };
    let mut params = vec![
        format!("v={PAIRING_LINK_V3_VERSION}"),
        format!("purpose={}", spec.purpose.as_str()),
        format!("id={}", url_encode(&spec.id)),
        format!("c={}", url_encode(code)),
        format!("exp={}", spec.exp),
    ];
    match spec.purpose {
        PairingPurpose::EscurelNode => {
            params.push(format!("k={}", b64url_encode(&spec.pin_bytes)));
        }
        PairingPurpose::EscurelCompanion => {
            params.push(format!("ok={}", hex_lower(&spec.pin_bytes)));
        }
    }
    if let Some(ref w) = spec.ws {
        params.push(format!("ws={}", url_encode(w)));
    }
    if let Some(ref n) = spec.name {
        params.push(format!("name={}", url_encode(n)));
    }
    format!("{scheme}://{authority}/pair#{}", params.join("&"))
}

proptest! {
    #![proptest_config(cfg())]

    /// Arbitrary Unicode strings, percent-encoding garbage, query/fragment smuggling,
    /// oversized inputs, and control chars NEVER panic in any pairing link parser.
    #[test]
    fn pairing_v3_arbitrary_strings_never_panic(
        raw in prop_oneof![
            ".{0,256}",
            "https://[a-z0-9.:\\[\\]@\\\\/?#%&=%+_-]{0,200}",
            // Oversized payload > 4096 bytes
            "[a-zA-Z0-9=&%#_.-]{0,64}".prop_map(|s| format!("https://gw.example.com/pair#v=3&c={}{}", "a".repeat(MAX_PAIRING_LINK_V3_BYTES + 16), s)),
        ],
    ) {
        let prod_opts = PairingLinkV3Options::default();
        let dev_opts = PairingLinkV3Options { allow_insecure_local_dev: true };
        let _ = trim_wrapping_chat_punctuation(&raw);
        let _ = looks_like_pairing_link(&raw);
        let _ = extract_pairing_link_from_text(&raw);
        let _ = parse_pairing_string(&raw, false);
        let _ = parse_pairing_string(&raw, true);

        if let Ok(link) = parse_pairing_link_v3(&raw, prod_opts) {
            prop_assert_eq!(link.version, PAIRING_LINK_V3_VERSION);
            prop_assert!(link.origin.starts_with("https://"), "prod opts must require https");
            prop_assert!(link.exp > 0 && link.exp <= MAX_JS_SAFE_INTEGER);
            let dbg = format!("{link:?}");
            prop_assert!(!dbg.contains(&link.code) || link.code.len() <= 3, "Debug must redact code");
        }
        if let Ok(link) = parse_pairing_link_v3(&raw, dev_opts) {
            prop_assert_eq!(link.version, PAIRING_LINK_V3_VERSION);
            if link.origin.starts_with("http://") {
                prop_assert_eq!(&link.host, "127.0.0.1");
            }
        }
    }

    /// Valid generated `v=3` links round-trip cleanly across DNS, IPv4, IPv6,
    /// ports, chat wrappers, Markdown extraction, and `PairingString` conversion.
    #[test]
    fn pairing_v3_valid_links_roundtrip_and_redact_secrets(
        spec in arb_valid_v3_spec(),
        wrapper in 0u8..5,
    ) {
        let secret_b64 = b64url_encode(&spec.secret_raw);
        let code = format!("{}.{secret_b64}", spec.claim_code);
        let uri = build_v3_uri("https", &spec, &code);
        let wrapped = match wrapper {
            0 => uri.clone(),
            1 => format!("<{uri}>"),
            2 => format!("({uri})."),
            3 => format!("`{uri}`"),
            _ => format!(" \"{uri}\" "),
        };

        let parsed = parse_pairing_link_v3(&wrapped, PairingLinkV3Options::default())
            .expect("valid v=3 link must parse");
        prop_assert_eq!(parsed.version, PAIRING_LINK_V3_VERSION);
        prop_assert_eq!(parsed.purpose, spec.purpose);
        prop_assert_eq!(&parsed.host, &spec.host.to_ascii_lowercase());
        prop_assert_eq!(parsed.port, spec.port.filter(|&p| p != 443));
        prop_assert_eq!(&parsed.id, &spec.id);
        prop_assert_eq!(&parsed.code, &code);
        prop_assert_eq!(parsed.exp, spec.exp);
        prop_assert_eq!(&parsed.workspace, &spec.ws);
        if let Some(ref parsed_name) = parsed.name {
            prop_assert!(parsed_name.chars().count() <= 64);
        }
        // Debug formatting MUST redact the secret code
        let debug_str = format!("{parsed:?}");
        prop_assert!(
            debug_str.contains("code: \"<redacted>\""),
            "Debug output must redact code field: {debug_str}"
        );
        prop_assert!(
            !debug_str.contains(&code),
            "Debug output leaked full pairing code: {debug_str}"
        );

        // Extraction from surrounding prose / Markdown link
        let prose = format!("Open [Pair]({uri}) in Escurel now.");
        let extracted = extract_pairing_link_from_text(&prose)
            .expect("must extract v=3 pairing link from prose");
        let reparsed_from_prose = parse_pairing_link_v3(&extracted, PairingLinkV3Options::default())
            .expect("extracted link must parse cleanly");
        prop_assert_eq!(&reparsed_from_prose.origin, &parsed.origin);
        prop_assert_eq!(&reparsed_from_prose.id, &parsed.id);
        prop_assert_eq!(&reparsed_from_prose.code, &parsed.code);
        prop_assert_eq!(&reparsed_from_prose.gateway_key_pin, &parsed.gateway_key_pin);
        prop_assert_eq!(&reparsed_from_prose.owner_key_pin, &parsed.owner_key_pin);
        prop_assert_eq!(reparsed_from_prose.exp, parsed.exp);
        prop_assert_eq!(&reparsed_from_prose.workspace, &parsed.workspace);
        // Trailing sentence `.` on display-only `name=` may intentionally be trimmed by chat cleanup;
        // every other URI must match verbatim.
        if !uri.ends_with('.') {
            prop_assert_eq!(extracted.as_str(), uri.as_str());
        }
        // When `c=` is the final parameter, chat punctuation trimming MUST NOT mutate `c`
        let code_last = format!("https://gw.example.com/pair#v=3&c={code}.");
        prop_assert_eq!(
            trim_wrapping_chat_punctuation(&code_last).expect("trim code_last"),
            code_last.as_str()
        );

        match spec.purpose {
            PairingPurpose::EscurelNode => {
                let expected_pin = b64url_encode(&spec.pin_bytes);
                prop_assert_eq!(parsed.gateway_key_pin.as_deref(), Some(expected_pin.as_str()));
                prop_assert!(parsed.owner_key_pin.is_none());
                let ps = parsed.to_node_pairing_string(false).expect("node link converts");
                prop_assert_eq!(ps.code.as_str(), spec.claim_code.as_str());
                prop_assert_eq!(ps.pair_secret_raw.as_slice(), spec.secret_raw.as_slice());
                let formatted = format_pairing_string(
                    &ps.gateway_origin,
                    &ps.code,
                    &ps.pair_secret_raw,
                    &ps.trust_root_thumbprint,
                )
                .expect("format pairing string");
                let reparsed = parse_pairing_string(&formatted, false).expect("reparse pairing string");
                prop_assert_eq!(reparsed, ps);
            }
            PairingPurpose::EscurelCompanion => {
                let expected_pin = hex_lower(&spec.pin_bytes);
                prop_assert!(parsed.gateway_key_pin.is_none());
                prop_assert_eq!(parsed.owner_key_pin.as_deref(), Some(expected_pin.as_str()));
                // Companion links MUST be refused by to_node_pairing_string
                prop_assert!(parsed.to_node_pairing_string(false).is_err());
            }
        }
    }

    /// Hostile mutations of a valid `v=3` link (insecure scheme, userinfo,
    /// query/path smuggling, duplicate/percent-aliased keys, unknown params,
    /// legacy `token=`, bad pins, control chars, wrong versions) ALWAYS fail closed.
    #[test]
    fn pairing_v3_hostile_mutations_fail_closed(
        spec in arb_valid_v3_spec(),
        attack in 0u8..13,
        ctrl_byte in prop_oneof![0u8..=0x1Fu8, Just(0x7Fu8)],
    ) {
        let code = format!("{}.{}", spec.claim_code, b64url_encode(&spec.secret_raw));
        let base = build_v3_uri("https", &spec, &code);
        let prod = PairingLinkV3Options::default();

        match attack {
            0 => {
                // Plain http:// always rejected in production (even for 127.0.0.1)
                let http_uri = base.replacen("https://", "http://", 1);
                let err = parse_pairing_link_v3(&http_uri, prod).expect_err("http must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::InsecureScheme);
            }
            1 => {
                // Non-https schemes (javascript:, ftp:, file:, ws:)
                for scheme in ["javascript", "ftp", "file", "ws", "data"] {
                    let bad = base.replacen("https://", &format!("{scheme}://"), 1);
                    let err = parse_pairing_link_v3(&bad, prod).expect_err("bad scheme must fail");
                    prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::InsecureScheme);
                }
            }
            2 => {
                // Userinfo smuggling `evil@host`
                let bad = base.replacen("https://", "https://attacker:pass@", 1);
                let err = parse_pairing_link_v3(&bad, prod).expect_err("userinfo must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::InvalidAuthority);
            }
            3 => {
                // Query string smuggling before `#`
                let bad = base.replacen("/pair#", "/pair?c=injected#", 1);
                let err = parse_pairing_link_v3(&bad, prod).expect_err("query must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::InvalidFormat);
            }
            4 => {
                // Wrong path or backslash smuggling
                for bad_path in ["/pair/#", "/pair2#", "/api/pair#", "\\pair#"] {
                    let bad = base.replacen("/pair#", bad_path, 1);
                    prop_assert!(parse_pairing_link_v3(&bad, prod).is_err());
                }
            }
            5 => {
                // Duplicate parameter key via percent-encoded key alias (`%63` == `c`)
                let bad = format!("{base}&%63=smuggled");
                let err = parse_pairing_link_v3(&bad, prod).expect_err("duplicate key must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::DuplicateKey);
            }
            6 => {
                // Unknown parameter rejected
                let bad = format!("{base}&extra_param=1");
                let err = parse_pairing_link_v3(&bad, prod).expect_err("unknown param must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::UnknownParameter);
            }
            7 => {
                // Legacy bearer token parameter rejected
                let bad = format!("{base}&token=secret_bearer");
                let err = parse_pairing_link_v3(&bad, prod).expect_err("token= must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::LegacyBearerToken);
            }
            8 => {
                // Percent-encoded control character in value
                let bad = format!("{base}&name=hello%{ctrl_byte:02X}world");
                // Notice: if `base` already had `&name=`, DuplicateKey or ControlCharacter both fail closed!
                let err = parse_pairing_link_v3(&bad, prod).expect_err("control char must fail");
                prop_assert!(matches!(
                    err.kind,
                    PairingLinkV3ErrorKind::ControlCharacter | PairingLinkV3ErrorKind::DuplicateKey
                ));
            }
            9 => {
                // Double `#` fragment smuggling
                let bad = format!("{base}#v=3&c=evil");
                let err = parse_pairing_link_v3(&bad, prod).expect_err("double # must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::InvalidFormat);
            }
            10 => {
                // Unsupported version (v=2, v=4, v=03)
                let bad2 = base.replacen("#v=3&", "#v=2&", 1);
                let err2 = parse_pairing_link_v3(&bad2, prod).expect_err("v=2 must fail");
                prop_assert_eq!(err2.kind, PairingLinkV3ErrorKind::UnsupportedVersion);

                let bad03 = base.replacen("#v=3&", "#v=03&", 1);
                let err03 = parse_pairing_link_v3(&bad03, prod).expect_err("v=03 must fail");
                prop_assert_eq!(err03.kind, PairingLinkV3ErrorKind::InvalidFormat);
            }
            11 => {
                // Corrupted pin length
                let bad = match spec.purpose {
                    PairingPurpose::EscurelNode => {
                        base.replacen(&format!("k={}", b64url_encode(&spec.pin_bytes)), "k=shortpin", 1)
                    }
                    PairingPurpose::EscurelCompanion => {
                        base.replacen(&format!("ok={}", hex_lower(&spec.pin_bytes)), "ok=deadbeef", 1)
                    }
                };
                let err = parse_pairing_link_v3(&bad, prod).expect_err("bad pin must fail");
                prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::InvalidPin);
            }
            _ => {
                // Allow-insecure-local-dev MUST still refuse http:// on any host != 127.0.0.1
                if !spec.host.eq_ignore_ascii_case("127.0.0.1") {
                    let http_uri = base.replacen("https://", "http://", 1);
                    let dev = PairingLinkV3Options { allow_insecure_local_dev: true };
                    let err = parse_pairing_link_v3(&http_uri, dev).expect_err("non-127.0.0.1 http must fail");
                    prop_assert_eq!(err.kind, PairingLinkV3ErrorKind::InsecureScheme);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 2. HTML/GFM Export & Drawing-Only SVG Sanitizer (`escurel_index::viz_export` + `viz`)
// ---------------------------------------------------------------------------

/// Inspect every emitted HTML tag inside `<article>...</article>` and
/// `<title>...</title>` of `export_page_html` output. Asserts:
/// - No dangerous tags (`script`, `iframe`, `object`, `embed`, `svg`, `foreignobject`, `style`)
/// - No `on*` event-handler attributes
/// - Every `<a href="...">` uses only `https://`, `http://`, or `mailto:`
/// - Every `<img src="...">` is either a validated `data:image/svg+xml;base64,...`
///   passing `validate_safe_svg`, an `http(s)://` URL, a safe raster base64 data URI,
///   or a safe relative path (never `javascript:`, `vbscript:`, `data:text/html`, `file:`, `..`).
fn assert_html_export_is_xss_safe(html: &str) -> Result<(), TestCaseError> {
    prop_assert!(
        html.contains("Content-Security-Policy") && html.contains("default-src 'none'"),
        "exported HTML must carry strict CSP meta tag"
    );
    let article_start = html
        .find("<article>")
        .ok_or_else(|| TestCaseError::fail("missing <article>"))?;
    let article_end = html
        .rfind("</article>")
        .ok_or_else(|| TestCaseError::fail("missing </article>"))?;
    let title_start = html
        .find("<title>")
        .ok_or_else(|| TestCaseError::fail("missing <title>"))?;
    let title_end = html
        .find("</title>")
        .ok_or_else(|| TestCaseError::fail("missing </title>"))?;

    let title_inner = &html[title_start + "<title>".len()..title_end];
    prop_assert!(
        !title_inner.contains('<') && !title_inner.contains('>'),
        "unescaped angle bracket in <title>: {title_inner}"
    );

    let article = &html[article_start + "<article>".len()..article_end];
    // Walk tags in `<article>`
    let bytes = article.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i;
            i += 1;
            let mut quote: Option<u8> = None;
            while i < bytes.len() {
                let b = bytes[i];
                match quote {
                    Some(q) if b == q => quote = None,
                    Some(_) => {}
                    None if b == b'"' || b == b'\'' => quote = Some(b),
                    None if b == b'>' => break,
                    None => {}
                }
                i += 1;
            }
            prop_assert!(i < bytes.len(), "unclosed HTML tag in article output");
            let tag_content = &article[start + 1..i];
            let trimmed = tag_content.trim();
            if !trimmed.starts_with('/') {
                let name_end = trimmed
                    .find(|c: char| c.is_whitespace() || c == '/')
                    .unwrap_or(trimmed.len());
                let tag_name = trimmed[..name_end].to_ascii_lowercase();
                prop_assert!(
                    !matches!(
                        tag_name.as_str(),
                        "script"
                            | "iframe"
                            | "object"
                            | "embed"
                            | "svg"
                            | "foreignobject"
                            | "style"
                            | "form"
                            | "base"
                            | "meta"
                            | "link"
                    ),
                    "forbidden raw HTML tag <{tag_name}> emitted in article"
                );
                let attr_slice = trimmed[name_end..].trim();
                // Parse attributes: name="value" or bare tokens
                let mut rest = attr_slice;
                while !rest.is_empty() {
                    rest = rest.trim_start();
                    if rest.is_empty() || rest == "/" {
                        break;
                    }
                    let eq_or_ws = rest
                        .find(|c: char| c == '=' || c.is_whitespace() || c == '/')
                        .unwrap_or(rest.len());
                    let attr_name = rest[..eq_or_ws].to_ascii_lowercase();
                    prop_assert!(
                        !attr_name.starts_with("on"),
                        "forbidden event handler attribute '{attr_name}' in tag <{tag_content}>"
                    );
                    rest = rest[eq_or_ws..].trim_start();
                    let attr_val = if let Some(after_eq) = rest.strip_prefix('=') {
                        let after_eq = after_eq.trim_start();
                        if let Some(after_q) = after_eq.strip_prefix('"') {
                            let end_q = after_q.find('"').ok_or_else(|| {
                                TestCaseError::fail("unclosed double-quoted attribute")
                            })?;
                            rest = &after_q[end_q + 1..];
                            Some(&after_q[..end_q])
                        } else if let Some(after_q) = after_eq.strip_prefix('\'') {
                            let end_q = after_q.find('\'').ok_or_else(|| {
                                TestCaseError::fail("unclosed single-quoted attribute")
                            })?;
                            rest = &after_q[end_q + 1..];
                            Some(&after_q[..end_q])
                        } else {
                            let end_v = after_eq
                                .find(|c: char| c.is_whitespace())
                                .unwrap_or(after_eq.len());
                            rest = &after_eq[end_v..];
                            Some(&after_eq[..end_v])
                        }
                    } else {
                        None
                    };

                    if let Some(val) = attr_val {
                        let low = val.to_ascii_lowercase();
                        if attr_name == "href" {
                            prop_assert!(
                                low.starts_with("https://")
                                    || low.starts_with("http://")
                                    || low.starts_with("mailto:"),
                                "unsafe <{tag_name} href=\"{val}\"> emitted"
                            );
                        } else if attr_name == "src" {
                            prop_assert!(
                                !low.starts_with("javascript:")
                                    && !low.starts_with("vbscript:")
                                    && !low.starts_with("data:text/html")
                                    && !low.starts_with("file:"),
                                "unsafe <{tag_name} src=\"{val}\"> emitted"
                            );
                            if let Some(b64) = val.strip_prefix("data:image/svg+xml;base64,") {
                                let decoded = BASE64.decode(b64.as_bytes()).map_err(|e| {
                                    TestCaseError::fail(format!("bad svg b64: {e}"))
                                })?;
                                let svg_str = std::str::from_utf8(&decoded)
                                    .map_err(|_| TestCaseError::fail("non-utf8 svg"))?;
                                prop_assert!(
                                    validate_safe_svg(svg_str).is_ok(),
                                    "emitted SVG data URI failed validate_safe_svg"
                                );
                            } else if low.starts_with("data:") {
                                prop_assert!(
                                    low.starts_with("data:image/png;base64,")
                                        || low.starts_with("data:image/jpeg;base64,")
                                        || low.starts_with("data:image/gif;base64,")
                                        || low.starts_with("data:image/webp;base64,"),
                                    "non-raster data URI in img src: {val}"
                                );
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    Ok(())
}

fn arb_hostile_markdown_fragment() -> impl Strategy<Value = String> {
    prop_oneof![
        ".{0,48}",
        Just("<script>alert(1)</script>".to_owned()),
        Just("</title><script>alert(1)</script>".to_owned()),
        Just("</article><img src=x onerror=alert(1)>".to_owned()),
        Just("<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>".to_owned()),
        Just("[xss](javascript:alert(1))".to_owned()),
        Just("[xss](JaVaScRiPt:alert(1))".to_owned()),
        Just("[xss](vbscript:msgbox(1))".to_owned()),
        Just("[xss](data:text/html,<script>alert(1)</script>)".to_owned()),
        Just("[xss](<javascript:alert(1)> \"title\")".to_owned()),
        Just("![evil](javascript:alert(1))".to_owned()),
        Just("![evil](vbscript:msgbox(1))".to_owned()),
        Just(
            "![evil](data:image/svg+xml;base64,PHN2Zz48c2NyaXB0PmFsZXJ0KDEpPC9zY3JpcHQ+PC9zdmc+)"
                .to_owned()
        ),
        Just("![evil](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)".to_owned()),
        Just("![evil](file:///etc/passwd)".to_owned()),
        Just("![evil](//evil.example/a.png)".to_owned()),
        Just("![evil](../secret.png)".to_owned()),
        Just("[![alt](javascript:alert(1))](javascript:alert(2))".to_owned()),
        Just(
            "[![alt](https://example.com/a.png)](https://example.com/\"onclick=\"alert(1))"
                .to_owned()
        ),
        Just("[ok](https://example.com/a?x=1&y=\"2\")".to_owned()),
        Just("- [x] **done** <script>alert(1)</script>\n- [ ] [bad](vbscript:1)".to_owned()),
        Just("[[skill::id|<b>label</b>]]".to_owned()),
        Just("> [!WARNING]\n> **bold _em ~~del~~_** `code`".to_owned()),
        Just("| A | B |\n|---|---|\n| <script> | [x](javascript:1) |".to_owned()),
        Just("```viz\nSELECT 1\n```".to_owned()),
        "[*_~`\\[\\]()<>\"'&|\\\\\n ]{1,64}",
    ]
}

fn arb_hostile_svg() -> impl Strategy<Value = String> {
    prop_oneof![
        // Disallowed elements
        prop_oneof![
            Just("script"),
            Just("foreignObject"),
            Just("iframe"),
            Just("object"),
            Just("embed"),
            Just("animate"),
            Just("set"),
            Just("style"),
            Just("a"),
            Just("handler"),
        ]
        .prop_map(|tag| format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><{tag}>alert(1)</{tag}></svg>"#
        )),
        // Event handler attributes with arbitrary casing
        prop_oneof![
            Just("onload"),
            Just("OnLoad"),
            Just("ONERROR"),
            Just("onclick"),
            Just("onmouseover"),
            Just("onbegin"),
        ]
        .prop_map(|ev| format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect {ev}="alert(1)" width="10" height="10"/></svg>"#
        )),
        // Unsafe href / xlink:href / style attribute values
        prop_oneof![
            Just(r#"<image href="javascript:alert(1)"/>"#),
            Just(r#"<image href="vbscript:msgbox(1)"/>"#),
            Just(r#"<image href="data:image/svg+xml;base64,PHN2Zy8+"/>"#),
            Just(r#"<image href="data:text/html;base64,PHNjcmlwdD4="/>"#),
            Just(r#"<image href="https://evil.example/track.png"/>"#),
            Just(r#"<image xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="javascript:alert(1)"/>"#),
            Just(r#"<use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="https://evil.example/sprite.svg#x"/>"#),
            Just(r#"<use href="https://evil.example/sprite.svg#x"/>"#),
            Just(r#"<rect style="fill:url(https://evil.example/x)"/>"#),
            Just(r#"<rect style="fill:url(#ok) url(https://evil.example/x)"/>"#),
            Just(r#"<rect style="background:expression(alert(1))"/>"#),
            Just(r#"<rect style="@import url('https://evil.example/a.css')"/>"#),
            Just(r#"<rect style="fill:\75rl(https://evil.example/x)"/>"#),
            Just(r#"<rect fill="image-set(url(#a))"/>"#),
        ]
        .prop_map(|inner| format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{inner}</svg>"#)),
        // XXE / DOCTYPE / PI / non-SVG namespace
        Just(r#"<!DOCTYPE svg [<!ENTITY xxe "boom">]><svg xmlns="http://www.w3.org/2000/svg"><text>&xxe;</text></svg>"#.to_owned()),
        Just(r#"<?xml version="1.0"?><?xml-stylesheet type="text/xsl" href="evil.xsl"?><svg xmlns="http://www.w3.org/2000/svg"/>"#.to_owned()),
        Just(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:h="http://www.w3.org/1999/xhtml"><h:script>alert(1)</h:script></svg>"#.to_owned()),
        // Excessive nesting depth (> 64)
        (65usize..=110).prop_map(|depth| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg">{}{}</svg>"#,
                "<g>".repeat(depth),
                "</g>".repeat(depth)
            )
        }),
    ]
}

proptest! {
    #![proptest_config(cfg())]

    /// `validate_safe_svg` never panics on arbitrary strings and ALWAYS rejects
    /// hostile SVG payloads (scripts, event handlers, unsafe schemes, XXE, deep nesting).
    #[test]
    fn validate_safe_svg_never_panics_and_rejects_hostile_payloads(
        arbitrary in ".*",
        hostile in arb_hostile_svg(),
    ) {
        let _ = validate_safe_svg(&arbitrary);
        prop_assert!(
            validate_safe_svg(&hostile).is_err(),
            "hostile SVG must be rejected: {hostile}"
        );
    }

    /// Valid drawing-only SVGs using allowlisted elements, `#fragment` refs, and
    /// safe raster data URIs on `<image>` pass `validate_safe_svg`.
    #[test]
    fn validate_safe_svg_accepts_drawing_only_svg(
        w in 1u32..=2000,
        h in 1u32..=2000,
        label in "[a-zA-Z0-9 _.-]{0,40}",
        depth in 1usize..=20,
    ) {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><defs><linearGradient id="g1"><stop offset="0%" stop-color="#0d7377"/></linearGradient></defs>{}<rect width="{w}" height="{h}" fill="url(#g1)"/><text>{label}</text><image href="data:image/png;base64,iVBORw0KGgo="/>{}</svg>"##,
            "<g>".repeat(depth),
            "</g>".repeat(depth),
        );
        prop_assert!(validate_safe_svg(&svg).is_ok(), "valid drawing SVG rejected: {svg}");
    }

    /// `export_page_html` on arbitrary Markdown + hostile HTML/SVG/JS fragments
    /// and hostile `RenderedVizBlock` entries NEVER panics and NEVER emits
    /// raw scripts, event handlers, or unsafe link/image schemes.
    #[test]
    fn export_page_html_never_panics_and_never_emits_xss(
        title in arb_hostile_markdown_fragment(),
        frags in prop::collection::vec(arb_hostile_markdown_fragment(), 0..=8),
        hostile_svg in arb_hostile_svg(),
        dark in any::<bool>(),
    ) {
        let body = frags.join("\n");
        let evil_uri = format!("data:image/svg+xml;base64,{}", BASE64.encode(hostile_svg.as_bytes()));
        let rendered = vec![RenderedVizBlock {
            index: 0,
            label: title.clone(),
            kind: "chart".to_owned(),
            src: Some(evil_uri),
            alt: Some(title.clone()),
            caption: Some(title.clone()),
            text_summary: Some(title.clone()),
            truncated: Some(true),
            active_filters: vec![],
            error: None,
            error_code: None,
        }];
        let theme = if dark { VizTheme::Dark } else { VizTheme::Light };
        let html = export_page_html(&title, &body, &rendered, theme)
            .expect("export_page_html succeeds");
        assert_html_export_is_xss_safe(&html)?;
    }

    /// Deeply nested Markdown (> 50 levels of quotes, lists, emphasis, brackets,
    /// unmatched backticks/wikilinks) NEVER overflows the stack and completes in
    /// bounded linear time.
    #[test]
    fn export_page_html_deep_nesting_completes_in_bounded_time(
        depth in 51usize..=120,
        pattern in 0u8..5,
    ) {
        let body = match pattern {
            0 => format!("{} deep quote text", "> ".repeat(depth)),
            1 => (0..depth)
                .map(|d| format!("{}- item {d}", "  ".repeat(d)))
                .collect::<Vec<_>>()
                .join("\n"),
            2 => format!("{}text{}", "*_~~".repeat(depth), "~~_*".repeat(depth)),
            3 => format!(
                "{}label{}",
                "[".repeat(depth),
                "](https://example.com)".repeat(depth)
            ),
            _ => format!(
                "{} {}",
                "[[".repeat(depth),
                "` ".repeat(depth)
            ),
        };
        let t0 = Instant::now();
        let html = export_page_html("Deep", &body, &[], VizTheme::Light)
            .expect("deep markdown export must succeed");
        let elapsed = t0.elapsed();
        prop_assert!(
            elapsed.as_millis() < 500,
            "deep nesting took {:?} (expected bounded linear time)",
            elapsed
        );
        assert_html_export_is_xss_safe(&html)?;
    }

    /// `export_page_markdown` rejects path-traversal/absolute/NUL `assets_rel_dir`
    /// and never emits unvalidated SVG assets.
    #[test]
    fn export_page_markdown_rejects_traversal_and_unsafe_svgs(
        bad_dir in prop_oneof![
            Just(String::new()),
            Just("   ".to_owned()),
            Just("/etc/passwd".to_owned()),
            Just("../escape".to_owned()),
            Just("assets/../../escape".to_owned()),
            Just("assets\\evil".to_owned()),
            Just("C:assets".to_owned()),
            Just("assets\0evil".to_owned()),
            Just(".".to_owned()),
        ],
        hostile_svg in arb_hostile_svg(),
        label in ".*",
    ) {
        let body = "```viz\nSELECT 1\n```\n";
        let evil_uri = format!("data:image/svg+xml;base64,{}", BASE64.encode(hostile_svg.as_bytes()));
        let rendered = vec![RenderedVizBlock {
            index: 0,
            label,
            kind: "chart".to_owned(),
            src: Some(evil_uri),
            alt: None,
            caption: None,
            text_summary: None,
            truncated: None,
            active_filters: vec![],
            error: None,
            error_code: None,
        }];
        prop_assert!(export_page_markdown(body, &rendered, &bad_dir).is_err());

        let bundle = export_page_markdown(body, &rendered, "assets")
            .expect("safe assets_rel_dir succeeds");
        prop_assert!(bundle.had_errors, "hostile SVG must be rejected with had_errors=true");
        prop_assert!(bundle.assets.is_empty(), "hostile SVG must never be emitted as asset");
    }
}

// ---------------------------------------------------------------------------
// 3. Frontmatter & ACL Parser (`escurel_md` + `escurel_index::acl`)
// ---------------------------------------------------------------------------

fn arb_hostile_yaml_frontmatter() -> impl Strategy<Value = String> {
    prop_oneof![
        ".{0,256}",
        // Malformed / control-char / duplicate-key / anchor YAML inside `---` fences
        ".{0,160}".prop_map(|y| format!("---\n{y}\n---\nBody\n")),
        // Duplicate keys & weird scalars
        ("[a-z_]{1,10}", ".{0,32}", ".{0,32}").prop_map(|(k, v1, v2)| {
            format!("---\nkind: instance\n{k}: {v1}\n{k}: {v2}\n---\nBody\n")
        }),
        // Deeply nested YAML flow maps/lists (20..90 levels)
        (20usize..=90).prop_map(|d| {
            format!(
                "---\nkind: instance\nnested: {}{}\n---\nBody\n",
                "[".repeat(d),
                "]".repeat(d)
            )
        }),
        (20usize..=90).prop_map(|d| {
            format!(
                "---\nkind: instance\nnested: {}a: 1{}\n---\nBody\n",
                "{a: ".repeat(d),
                "}".repeat(d)
            )
        }),
        // UTF-8 BOM + CRLF + control chars
        ".{0,64}"
            .prop_map(|s| format!("\u{feff}---\r\nkind: instance\r\nskill: {s}\r\n---\r\nbody")),
    ]
}

fn arb_weird_principal() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("admin".to_owned()),
        Just("owner".to_owned()),
        Just("public".to_owned()),
        Just("*".to_owned()),
        Just("alice\0".to_owned()),
        Just("alice\n".to_owned()),
        Just("alice ".to_owned()),
        Just(" alice".to_owned()),
        Just("../alice".to_owned()),
        Just("ALICE".to_owned()),
        "[^\x00]{0,32}",
    ]
    .prop_filter("must not equal real owner 'alice'", |s| s != "alice")
}

fn arb_hostile_groups() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec(
        prop_oneof![
            Just("admin".to_owned()),
            Just("owner".to_owned()),
            Just("public".to_owned()),
            Just("ADMIN".to_owned()),
            Just("team-finance\0".to_owned()),
            Just("team-finance ".to_owned()),
            Just("*".to_owned()),
            Just(String::new()),
            "[a-zA-Z0-9_:.-]{0,24}",
        ]
        .prop_filter("not real team-finance group", |g| g != "team-finance"),
        0..=6,
    )
}

fn arb_hostile_fm_json() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(json!({"kind": "instance", "skill": "secret_note", "id": "x", "owner": "alice"})),
        Just(json!({"kind": "instance", "skill": "secret_note", "id": "x", "owner": ["alice"]})),
        Just(json!({"kind": "instance", "skill": "secret_note", "id": "x", "owner": null})),
        Just(json!({"kind": "instance", "skill": "secret_note", "id": "x", "acl": "public"})),
        Just(
            json!({"kind": "instance", "skill": "secret_note", "id": "x", "acl": {"read": [123, null, {}]}})
        ),
        Just(json!({"kind": "instance", "skill": "finance", "id": "f1"})),
        Just(
            json!({"kind": "instance", "skill": "finance", "id": "f1", "acl": {"read": ["admin"]}})
        ),
        Just(json!({"kind": "instance", "skill": "agent", "id": "bot1"})),
        Just(json!({})),
        Just(Value::Null),
    ]
}

proptest! {
    #![proptest_config(cfg())]

    /// Arbitrary malformed YAML frontmatter, control chars, duplicate keys,
    /// deeply nested maps/lists, and weird markdown bodies NEVER panic across
    /// `escurel_md` parsers and helpers.
    #[test]
    fn frontmatter_yaml_parsers_never_panic(doc in arb_hostile_yaml_frontmatter()) {
        let _ = escurel_md::parse(&doc);
        let _ = escurel_md::split_frontmatter(&doc);
        let _ = escurel_md::wikilink::parse_wikilinks(&doc);
        let _ = escurel_md::skill_md::import(&doc);
        let _ = escurel_md::set_frontmatter_bool(&doc, "archived", true);
        let _ = escurel_md::set_frontmatter_str(&doc, "scenario", Some("test"));
        let _ = escurel_md::set_frontmatter_scalar(&doc, "token_epoch", "2");
        let _ = escurel_md::rewrite_legacy_type_key(&doc);
    }

    /// Valid YAML frontmatter renders and round-trips through `escurel_md::parse`
    /// while preserving `kind:` and scalar string fields.
    #[test]
    fn frontmatter_render_parse_roundtrip(
        is_skill in any::<bool>(),
        id in "[a-z][a-z0-9_-]{0,24}",
        owner in "[a-zA-Z0-9._@-]{1,32}",
        body in "[a-zA-Z0-9 \n#*_.-]{0,128}",
    ) {
        let mut fields = escurel_md::YamlMapping::new();
        let kind_str = if is_skill { "skill" } else { "instance" };
        fields.insert(
            escurel_md::YamlValue::String("kind".to_owned()),
            escurel_md::YamlValue::String(kind_str.to_owned()),
        );
        fields.insert(
            escurel_md::YamlValue::String("id".to_owned()),
            escurel_md::YamlValue::String(id.clone()),
        );
        fields.insert(
            escurel_md::YamlValue::String("owner".to_owned()),
            escurel_md::YamlValue::String(owner.clone()),
        );
        let rendered = escurel_md::render_page(&fields, &body).expect("render page");
        let parsed = escurel_md::parse(&rendered).expect("reparse rendered page");
        prop_assert_eq!(
            parsed.frontmatter.page_kind,
            if is_skill { escurel_md::PageKind::Skill } else { escurel_md::PageKind::Instance }
        );
        prop_assert_eq!(
            parsed.frontmatter.fields.get("id").and_then(escurel_md::YamlValue::as_str),
            Some(id.as_str())
        );
        prop_assert_eq!(
            parsed.frontmatter.fields.get("owner").and_then(escurel_md::YamlValue::as_str),
            Some(owner.as_str())
        );
        prop_assert_eq!(parsed.body, body.as_str());
    }

    /// Real `Indexer` ACL checks fail closed on hostile principals, reserved-group
    /// smuggling (`admin`/`owner`/`public` in `token_groups`), malformed frontmatter,
    /// admin-only `agent` writes, and fake workflow-produced filenames.
    #[test]
    fn acl_indexer_fails_closed_for_unprivileged_and_hostile_callers(
        subject in arb_weird_principal(),
        token_groups in arb_hostile_groups(),
        fm in arb_hostile_fm_json(),
        fake_slug in "[a-z0-9-]{1,16}",
        fake_hex in "[0-9a-f]{12}",
        check_forged_finance in any::<bool>(),
    ) {
        let h = acl_harness();
        let caller = AclCaller {
            subject: &subject,
            is_admin: false,
            token_groups: &token_groups,
            ..AclCaller::default()
        };

        // `parse_fields` and `write_groups` never panic on arbitrary frontmatter JSON
        let _ = parse_fields(&fm);
        let _ = write_groups(None);

        h.rt.block_on(async {
            // 1. Reading alice's private instance or finance instance must fail closed
            // even when `token_groups` tries to smuggle "admin", "owner", or "public"!
            let ctx = h
                .indexer
                .acl_context(&caller, &h.skills)
                .await
                .expect("build acl_context");
            let alice_fm = json!({
                "kind": "instance",
                "skill": "secret_note",
                "id": "alice-1",
                "owner": "alice"
            });
            let can_read_private = h
                .indexer
                .may_read_instance_in(&ctx, &caller, "secret_note", &alice_fm)
                .await
                .expect("acl read private");
            prop_assert!(
                !can_read_private,
                "non-owner with groups {:?} read private instance",
                token_groups
            );

            let finance_fm = json!({
                "kind": "instance",
                "skill": "finance",
                "id": "q4"
            });
            let can_read_finance = h
                .indexer
                .may_read_instance_in(&ctx, &caller, "finance", &finance_fm)
                .await
                .expect("acl read finance");
            prop_assert!(
                !can_read_finance,
                "non-member with groups {:?} read finance instance",
                token_groups
            );

            // 2. Admin-only `agent` writes (direct + forged workflow output) ALWAYS fail closed
            let can_write_agent = h
                .indexer
                .may_write_instance(&caller, "agent", None, &fm)
                .await
                .expect("acl write agent");
            prop_assert!(!can_write_agent, "non-admin wrote admin-only agent instance");

            let forged_agent_id =
                format!("markdown/instances/agent/{fake_slug}-step-{fake_hex}.md");
            let forged_agent_md = format!(
                "---\nkind: instance\nskill: agent\nid: {fake_slug}-step-{fake_hex}\n---\n\nForged.\n"
            );
            let can_write_forged_agent = h
                .indexer
                .may_write_page(&caller, &forged_agent_id, &forged_agent_md)
                .await
                .expect("acl write forged agent");
            prop_assert!(
                !can_write_forged_agent,
                "forged workflow output bypassed agent ACL"
            );

            // 3. Group-restricted `finance` writes (hostile JSON frontmatter + forged workflow page)
            if check_forged_finance {
                let forged_finance_id =
                    format!("markdown/instances/finance/{fake_slug}-step-{fake_hex}.md");
                let forged_finance_md = format!(
                    "---\nkind: instance\nskill: finance\nid: {fake_slug}-step-{fake_hex}\n---\n\nForged.\n"
                );
                let can_write_forged_finance = h
                    .indexer
                    .may_write_page(&caller, &forged_finance_id, &forged_finance_md)
                    .await
                    .expect("acl write forged finance");
                prop_assert!(
                    !can_write_forged_finance,
                    "forged workflow output bypassed finance ACL"
                );
            } else {
                let can_write_finance = h
                    .indexer
                    .may_write_instance(&caller, "finance", None, &fm)
                    .await
                    .expect("acl write finance");
                prop_assert!(!can_write_finance, "non-member wrote finance instance");
            }

            Ok(())
        })?;
    }

    /// Arbitrary `page-chat:` identifiers NEVER panic in `page_chat_page_id`,
    /// `is_page_chat`, or `Indexer::may_access_chat`, and malformed or foreign
    /// `page-chat:` IDs always fail closed for non-admin callers.
    #[test]
    fn acl_page_chat_and_machine_caller_invariants_fail_closed(
        raw_chat in prop_oneof![
            ".{0,128}",
            "page-chat:[a-zA-Z0-9:./_\\\\-]{0,100}",
            Just("page-chat:v1:deadbeef:markdown/instances/secret_note/..".to_owned()),
            Just("page-chat:v1:deadbeef:markdown/instances/secret_note/.".to_owned()),
            Just("page-chat:v1:deadbeef:markdown/instances/secret_note/alice-1.md".to_owned()),
        ],
        subject in arb_weird_principal(),
        is_admin in any::<bool>(),
        has_run_id in any::<bool>(),
        has_agent_skill in any::<bool>(),
        has_actor in any::<bool>(),
    ) {
        let parsed_pid = page_chat_page_id(&raw_chat);
        if parsed_pid.is_some() {
            prop_assert!(is_page_chat(&raw_chat));
        }

        // Any machine caller (run_id | agent_skill | actor) MUST NEVER pass `may_keep_books`
        let machine_caller = AclCaller {
            subject: &subject,
            is_admin,
            run_id: has_run_id.then_some("run-1"),
            agent_skill: has_agent_skill.then_some("notes"),
            actor: has_actor.then_some("runner-1"),
            service: Some(escurel_types::service_role::ServiceRole::Runner),
            ..AclCaller::default()
        };
        if has_run_id || has_agent_skill || has_actor {
            prop_assert!(machine_caller.is_machine());
            prop_assert!(!machine_caller.may_keep_books());
        }

        // Non-admin caller on any `page-chat:` group without matching sha256(subject) fails closed
        if is_page_chat(&raw_chat) {
            let h = acl_harness();
            let non_admin = AclCaller {
                subject: &subject,
                is_admin: false,
                ..AclCaller::default()
            };
            let allowed = h
                .rt
                .block_on(h.indexer.may_access_chat(&non_admin, &raw_chat))
                .expect("may_access_chat");
            // Even if `raw_chat` accidentally started with our random hash, none of the
            // seeded pages are owned by `subject` (`subject != "alice"`).
            prop_assert!(!allowed, "non-admin gained access to page-chat '{raw_chat}'");
        }
    }
}

// ---------------------------------------------------------------------------
// 4. `NetGuard` / SSRF & Loopback Classifier (`escurel_server::egress` + `escurel_net`)
// ---------------------------------------------------------------------------

fn arb_non_public_v4() -> impl Strategy<Value = Ipv4Addr> {
    prop_oneof![
        // 0.0.0.0/8 (unspecified / "this network")
        (any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(0, b, c, d)),
        // 127.0.0.0/8 (loopback)
        (any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(127, b, c, d)),
        // 10.0.0.0/8 (RFC 1918)
        (any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(10, b, c, d)),
        // 172.16.0.0/12 (RFC 1918)
        (16u8..=31, any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(172, b, c, d)),
        // 192.168.0.0/16 (RFC 1918)
        (any::<u8>(), any::<u8>()).prop_map(|(c, d)| Ipv4Addr::new(192, 168, c, d)),
        // 169.254.0.0/16 (link-local & cloud metadata 169.254.169.254)
        (any::<u8>(), any::<u8>()).prop_map(|(c, d)| Ipv4Addr::new(169, 254, c, d)),
        Just(Ipv4Addr::new(169, 254, 169, 254)),
        // 100.64.0.0/10 (CGNAT)
        (64u8..=127, any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(100, b, c, d)),
        // 192.0.0.0/24 (IETF protocol) & 192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24 (docs)
        any::<u8>().prop_map(|d| Ipv4Addr::new(192, 0, 0, d)),
        any::<u8>().prop_map(|d| Ipv4Addr::new(192, 0, 2, d)),
        any::<u8>().prop_map(|d| Ipv4Addr::new(198, 51, 100, d)),
        any::<u8>().prop_map(|d| Ipv4Addr::new(203, 0, 113, d)),
        // 198.18.0.0/15 (benchmarking)
        (18u8..=19, any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(198, b, c, d)),
        // 224.0.0.0/4 multicast + 240.0.0.0/4 reserved + 255.255.255.255 broadcast
        (224u8..=255, any::<u8>(), any::<u8>(), any::<u8>())
            .prop_map(|(a, b, c, d)| Ipv4Addr::new(a, b, c, d)),
    ]
}

fn arb_non_public_v6() -> impl Strategy<Value = Ipv6Addr> {
    prop_oneof![
        Just(Ipv6Addr::UNSPECIFIED),
        Just(Ipv6Addr::LOCALHOST),
        // ULA fc00::/7
        (0xfc00u16..=0xfdff, any::<[u16; 7]>())
            .prop_map(|(h, t)| { Ipv6Addr::new(h, t[0], t[1], t[2], t[3], t[4], t[5], t[6]) }),
        // Link-local fe80::/10
        (0xfe80u16..=0xfebf, any::<[u16; 7]>())
            .prop_map(|(h, t)| { Ipv6Addr::new(h, t[0], t[1], t[2], t[3], t[4], t[5], t[6]) }),
        // Site-local fec0::/10
        (0xfec0u16..=0xfeff, any::<[u16; 7]>())
            .prop_map(|(h, t)| { Ipv6Addr::new(h, t[0], t[1], t[2], t[3], t[4], t[5], t[6]) }),
        // Multicast ff00::/8
        (0xff00u16..=0xffff, any::<[u16; 7]>())
            .prop_map(|(h, t)| { Ipv6Addr::new(h, t[0], t[1], t[2], t[3], t[4], t[5], t[6]) }),
        // Documentation 2001:db8::/32
        any::<[u16; 6]>()
            .prop_map(|t| { Ipv6Addr::new(0x2001, 0x0db8, t[0], t[1], t[2], t[3], t[4], t[5]) }),
        // Teredo 2001:0000::/32
        any::<[u16; 6]>()
            .prop_map(|t| { Ipv6Addr::new(0x2001, 0x0000, t[0], t[1], t[2], t[3], t[4], t[5]) }),
        // Benchmarking 2001:2::/48 (RFC 5180)
        any::<[u16; 5]>()
            .prop_map(|t| { Ipv6Addr::new(0x2001, 0x0002, 0, t[0], t[1], t[2], t[3], t[4]) }),
        // ORCHID / ORCHIDv2 2001:10::/28 & 2001:20::/28 (RFC 4843 / 7343)
        (
            prop_oneof![0x0010u16..=0x001f, 0x0020u16..=0x002f],
            any::<[u16; 6]>()
        )
            .prop_map(|(s1, t)| { Ipv6Addr::new(0x2001, s1, t[0], t[1], t[2], t[3], t[4], t[5]) }),
        // Discard-only 100::/64 (RFC 6666)
        any::<[u16; 4]>().prop_map(|t| { Ipv6Addr::new(0x0100, 0, 0, 0, t[0], t[1], t[2], t[3]) }),
        // SIIT IPv4-translated ::ffff:0:a.b.c.d (RFC 2765)
        arb_non_public_v4().prop_map(|v4| {
            let o = v4.octets();
            Ipv6Addr::new(
                0,
                0,
                0,
                0,
                0xffff,
                0,
                u16::from_be_bytes([o[0], o[1]]),
                u16::from_be_bytes([o[2], o[3]]),
            )
        }),
        // IPv4-mapped ::ffff:a.b.c.d wrapping ANY non-public IPv4
        arb_non_public_v4().prop_map(|v4| v4.to_ipv6_mapped()),
        // IPv4-compatible ::a.b.c.d wrapping ANY non-public IPv4
        arb_non_public_v4().prop_map(|v4| {
            let o = v4.octets();
            Ipv6Addr::new(
                0,
                0,
                0,
                0,
                0,
                0,
                u16::from_be_bytes([o[0], o[1]]),
                u16::from_be_bytes([o[2], o[3]]),
            )
        }),
        // NAT64 well-known 64:ff9b::a.b.c.d wrapping ANY non-public IPv4
        arb_non_public_v4().prop_map(|v4| {
            let o = v4.octets();
            Ipv6Addr::new(
                0x0064,
                0xff9b,
                0,
                0,
                0,
                0,
                u16::from_be_bytes([o[0], o[1]]),
                u16::from_be_bytes([o[2], o[3]]),
            )
        }),
        // 6to4 2002:aabb:ccdd::/48 wrapping ANY non-public IPv4
        (arb_non_public_v4(), any::<[u16; 5]>()).prop_map(|(v4, t)| {
            let o = v4.octets();
            Ipv6Addr::new(
                0x2002,
                u16::from_be_bytes([o[0], o[1]]),
                u16::from_be_bytes([o[2], o[3]]),
                t[0],
                t[1],
                t[2],
                t[3],
                t[4],
            )
        }),
    ]
}

fn arb_mixed_case_localhost() -> impl Strategy<Value = String> {
    (
        prop::array::uniform9(any::<bool>()),
        any::<bool>(), // trailing dot
        prop_oneof![Just(""), Just(" "), Just("\t")],
    )
        .prop_map(|(upper, dot, pad)| {
            let base = "localhost";
            let mut s: String = base
                .chars()
                .zip(upper)
                .map(|(c, u)| if u { c.to_ascii_uppercase() } else { c })
                .collect();
            if dot {
                s.push('.');
            }
            format!("{pad}{s}{pad}")
        })
}

proptest! {
    #![proptest_config(cfg())]

    /// `escurel_server::egress::is_public_ip` and strict `Egress::client_for`
    /// NEVER classify private, loopback, link-local, metadata, CGNAT, ULA,
    /// unspecified, multicast, documentation, or IPv6-wrapped private IPs as public.
    #[test]
    fn egress_ssrf_never_allows_private_metadata_loopback_or_wrapped_ipv6(
        v4 in arb_non_public_v4(),
        v6 in arb_non_public_v6(),
        port in 1u16..=65535,
    ) {
        prop_assert!(!is_public_ip(IpAddr::V4(v4)), "non-public IPv4 allowed: {v4}");
        prop_assert!(!is_public_ip(IpAddr::V6(v6)), "non-public IPv6 allowed: {v6}");

        let h = acl_harness();
        let egress = Egress::new(EgressPolicy::default());
        h.rt.block_on(async {
            for url in [
                format!("https://{v4}:{port}/mcp"),
                format!("http://{v4}:{port}/mcp"),
                format!("https://[{v6}]:{port}/mcp"),
                format!("http://[{v6}]:{port}/mcp"),
            ] {
                let err = egress
                    .client_for(&url)
                    .await
                    .expect_err("strict egress must refuse non-public IP URL");
                prop_assert!(
                    matches!(err, EgressError::AddressNotAllowed | EgressError::SchemeNotAllowed),
                    "unexpected error for {url}: {err:?}"
                );
            }

            // Plain http:// even to a public IP must be refused by default policy
            let http_pub = egress
                .client_for(&format!("http://93.184.216.34:{port}/"))
                .await
                .expect_err("http to public IP must fail");
            prop_assert_eq!(http_pub, EgressError::SchemeNotAllowed);

            // URL with embedded credentials must be refused
            let cred_url = egress
                .client_for(&format!("https://user:pass@93.184.216.34:{port}/"))
                .await
                .expect_err("userinfo in egress URL must fail");
            prop_assert_eq!(cred_url, EgressError::BadUrl("credentials in the URL"));

            Ok(())
        })?;
    }

    /// Arbitrary hostnames, URLs, IPv4/IPv6 forms, weird ports/userinfo, and
    /// proxy/no_proxy lists NEVER panic in `escurel-net`, `datazoo-link-core`,
    /// `datazoo-link-node`, or `EgressPolicy::from_source`.
    #[test]
    fn netguard_and_url_parsers_never_panic_on_arbitrary_inputs(
        raw_host in ".*",
        raw_url in prop_oneof![
            ".{0,200}",
            "[a-z]{0,10}://[a-zA-Z0-9.:@\\[\\]%/_?#-]{0,120}",
        ],
        no_proxy in ".{0,128}",
        port in any::<u16>(),
    ) {
        let _ = is_loopback_host(&raw_host);
        let _ = is_loopback_host_extended(&raw_host);
        let _ = parse_url(&raw_url);
        let _ = parse_proxy_url(&raw_url);
        let _ = validate_persistable_proxy_url(&raw_url);
        let _ = proxy_bypass(&raw_host, port, &no_proxy);

        // `EgressPolicy::from_source` never panics on arbitrary env values
        let mut env_map = HashMap::new();
        env_map.insert("ESCUREL_EGRESS_ALLOW_LOOPBACK".to_owned(), raw_host.clone());
        env_map.insert("ESCUREL_SQL_OBJECT_PREFIXES".to_owned(), raw_url.clone());
        let _ = EgressPolicy::from_source(&|k| env_map.get(k).cloned());

        // `build_proxy_config_with_provider` with arbitrary URL never panics
        let section = NetworkProxySection {
            mode: NetworkProxyMode::Manual,
            url: Some(raw_url.clone()),
            no_proxy: Some(no_proxy),
            ..NetworkProxySection::default()
        };
        let _ = build_proxy_config_with_provider(&section, None, None, None);
    }

    /// Loopback classifier invariants: mixed-case/trailing-dot `LOCALHOST.`,
    /// `127.0.0.0/8`, `::1`, and `::ffff:127.0.0.0/104` are ALWAYS classified as
    /// loopback and ALWAYS bypass manual HTTP proxies via `Direct`, while
    /// non-loopback hosts/public IPs are NEVER misclassified as loopback.
    #[test]
    fn loopback_classifier_and_proxy_bypass_invariants(
        lh in arb_mixed_case_localhost(),
        b in any::<u8>(),
        c in any::<u8>(),
        d in any::<u8>(),
        port in 1u16..=65535,
        evil_suffix in "[a-z0-9-]{1,12}",
    ) {
        let v4_lo = format!("127.{b}.{c}.{d}");
        let v6_mapped_lo = format!("::ffff:127.{b}.{c}.{d}");
        let v6_mapped_bracket = format!("[::ffff:127.{b}.{c}.{d}]");

        prop_assert!(is_loopback_host_extended(&lh), "mixed-case localhost missed: {lh:?}");
        prop_assert!(is_loopback_host_extended(&v4_lo), "127/8 missed: {v4_lo}");
        prop_assert!(is_loopback_host_extended(&format!("{v4_lo}.")), "trailing-dot 127/8 missed");
        prop_assert!(is_loopback_host_extended("::1"));
        prop_assert!(is_loopback_host_extended("[::1]"));
        prop_assert!(is_loopback_host_extended(&v6_mapped_lo), "::ffff:127/8 missed");
        prop_assert!(is_loopback_host_extended(&v6_mapped_bracket), "[::ffff:127/8] missed");
        // Short / octal / hex / integer `inet_aton` loopback encodings
        let short_lo = format!("127.{d}");
        let octal_lo = format!("0177.0.0.{d}");
        let hex_lo = format!("0x7f.0.0.{d}");
        let dec_ip: u32 = (127u32 << 24) | (u32::from(b) << 16) | (u32::from(c) << 8) | u32::from(d);
        let dec_lo = dec_ip.to_string();
        prop_assert!(is_loopback_host_extended(&short_lo));
        prop_assert!(is_loopback_host_extended(&octal_lo));
        prop_assert!(is_loopback_host_extended(&hex_lo));
        prop_assert!(is_loopback_host_extended(&dec_lo));

        // Non-loopback lookalikes must NEVER classify as loopback
        let lookalike_domain = format!("localhost.{evil_suffix}.example");
        let lookalike_ip = format!("127.0.0.1.{evil_suffix}.example");
        prop_assert!(!is_loopback_host_extended(&lookalike_domain));
        prop_assert!(!is_loopback_host_extended(&lookalike_ip));
        prop_assert!(!is_loopback_host_extended("169.254.169.254"));
        prop_assert!(!is_loopback_host_extended("8.8.8.8"));
        prop_assert!(!is_loopback_host_extended("0.0.0.0"));

        // Manual proxy resolver MUST route loopback URLs directly (never leak local bearer tokens)
        let proxy_cfg = ProxyConfig {
            mode: ProxyMode::Manual,
            manual_url: Some("http://proxy.corp.example:8080".to_owned()),
            no_proxy: None,
            username: None,
            password_provider: None,
            ca_bundle_path: None,
        };
        let resolver = make_effective_proxy_resolver(&proxy_cfg);
        for target in [
            format!("http://{v4_lo}:{port}/mcp"),
            format!("http://[::1]:{port}/mcp"),
            format!("http://{}:{port}/mcp", lh.trim()),
        ] {
            let res = resolver
                .resolve_detailed(&target)
                .expect("loopback proxy resolution succeeds");
            prop_assert_eq!(
                res.routes.first(),
                Some(&ProxyRoute::Direct),
                "loopback URL {} was NOT routed Direct: {:?}",
                target,
                res.routes
            );
        }

        // Persistable proxy URL validation MUST always reject embedded userinfo
        let proxy_with_creds = format!("http://user:secret@proxy.{evil_suffix}.example:8080");
        prop_assert!(validate_persistable_proxy_url(&proxy_with_creds).is_err());
        let socks_proxy = format!("socks5://proxy.{evil_suffix}.example:1080");
        prop_assert!(validate_persistable_proxy_url(&socks_proxy).is_err());
    }
}
