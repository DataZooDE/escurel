//! Distributed runtimes (#818): what a runner advertises and what work asks for.
//!
//! A runner registers itself as an instance of the `runtime` system skill
//! (its harnesses, labels and capacity), and a skill page or an event may
//! declare `requires: {harness, labels}`. The runner reads both and skips an
//! inbox item it cannot satisfy *before* claiming it, so routing stays on the
//! runner side and the gateway stays automation-free. The parser lives here
//! because the indexer's validator, the gateway's `capture_event` check and
//! the runner must agree on one grammar.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Skill id of runtime registrations: `markdown/instances/escurel-runtime/<slug>.md`.
/// Namespaced (`escurel-`) so a tenant's own `runtime` skill is not escurel's.
pub const RUNTIME_SKILL: &str = "escurel-runtime";

/// The id runtime registrations had before v2026.11.21.
pub const LEGACY_RUNTIME_SKILL: &str = "runtime";

/// A label is a short token such as `site:muc` or `has:sap-gui`.
pub const MAX_LABEL_LEN: usize = 64;

/// Longest valid model identifier on a manual start (`1..=128` chars).
pub const MAX_MODEL_LEN: usize = 128;

/// Reserved prefix for runner identity labels auto-pushed at boot (`runner:<slug>`).
pub const RUNNER_LABEL_PREFIX: &str = "runner:";

/// Reserved prefix for runner ledger labels auto-pushed at boot (`ledger:<id>`).
pub const LEDGER_LABEL_PREFIX: &str = "ledger:";

/// Canonical reasoning / thinking effort level across harnesses.
///
/// Absent (`None`) means inherit / harness default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    Low,
    Medium,
    High,
    Max,
}

impl ThinkingLevel {
    /// Every canonical thinking level in ascending effort order.
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Max];

    /// Canonical wire spelling (`low` | `medium` | `high` | `max`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }

    /// Parse a thinking level (case-insensitive, surrounding whitespace trimmed).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "max" => Some(Self::Max),
            _ => None,
        }
    }
}

impl std::fmt::Display for ThinkingLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ThinkingLevel {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| {
            format!("invalid thinking level `{s}`: expected low, medium, high, or max")
        })
    }
}

/// Thinking levels advertised and supported by `harness`.
///
/// - `claude`, `codex`, `agy`: `low | medium | high | max`
/// - `gemini`, `gemini-vertex`, `alibaba`, `hetzner`, `openai-compatible`: `low | medium | high`
/// - `echo`, `muse`, `delegate` (and unknown harnesses): empty (`[]`)
#[must_use]
pub fn harness_thinking_levels(harness: &str) -> &'static [ThinkingLevel] {
    match harness {
        "claude" | "codex" | "agy" => &[
            ThinkingLevel::Low,
            ThinkingLevel::Medium,
            ThinkingLevel::High,
            ThinkingLevel::Max,
        ],
        "gemini" | "gemini-vertex" | "alibaba" | "hetzner" | "openai-compatible" => &[
            ThinkingLevel::Low,
            ThinkingLevel::Medium,
            ThinkingLevel::High,
        ],
        _ => &[],
    }
}

/// Whether `label` uses a runner-managed identity prefix (`runner:` or `ledger:`)
/// that operator-supplied `ESCUREL_RUNNER_LABELS` must not forge.
#[must_use]
pub fn is_reserved_operator_label(label: &str) -> bool {
    let lower = label.to_ascii_lowercase();
    lower.starts_with(RUNNER_LABEL_PREFIX) || lower.starts_with(LEDGER_LABEL_PREFIX)
}

/// Deterministic identity label auto-pushed by a runner at boot:
/// `runner:<slug>` with the slug truncated so the total length is `<= MAX_LABEL_LEN` (64).
#[must_use]
pub fn runner_identity_label(runner_id: &str) -> String {
    let max_slug = MAX_LABEL_LEN - RUNNER_LABEL_PREFIX.len();
    let slug: String = runtime_slug(runner_id).chars().take(max_slug).collect();
    format!("{RUNNER_LABEL_PREFIX}{slug}")
}

/// Whether `s` is a valid model identifier (`1..=128` chars of `[A-Za-z0-9._:/@-]`).
#[must_use]
pub fn is_valid_model_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_MODEL_LEN
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '-'))
}

/// Whether `provenance` represents a direct human manual pin targeting this runner's
/// exact identity label (`runner:<own-slug>`).
///
/// Hardened guard for `exclusive: true` runners:
/// 1. `provenance.manual.requested_by` is present and non-empty (server-stamped by
///    `capture_event`), and matches `provenance.captured_by` when present;
/// 2. `provenance.captured_via` is absent (not an agent run or chat bridge);
/// 3. `!requested_by.starts_with("agent:")`;
/// 4. `provenance.requires` is valid and its `labels` contain `own_identity_label`.
#[must_use]
pub fn is_direct_manual_pin(provenance: &Value, own_identity_label: &str) -> bool {
    let Some(manual) = provenance.get("manual").and_then(Value::as_object) else {
        return false;
    };
    let Some(requested_by) = manual
        .get("requested_by")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    if requested_by.starts_with("agent:") {
        return false;
    }
    if provenance.get("captured_via").is_some_and(|v| !v.is_null()) {
        return false;
    }
    if let Some(captured_by) = provenance.get("captured_by").and_then(Value::as_str)
        && captured_by != requested_by
    {
        return false;
    }
    let Some(event_req) = Requires::declared(provenance.get("requires")) else {
        return false;
    };
    !event_req.invalid && event_req.labels.iter().any(|l| l == own_identity_label)
}

/// What a skill or an event needs from the runner that takes it.
///
/// Every condition must hold: the runner offers `harness` (its default or an
/// allow-listed one) and carries every label in `labels`. A `requires:` that
/// is declared but malformed is kept as [`Requires::invalid`] and satisfied by
/// nobody: reading it as "no requirement" would route the work to any runner,
/// which is the opposite of what its author asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requires {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Declared but unreadable; no runner satisfies it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub invalid: bool,
}

impl Requires {
    /// Parse a declared `requires:` value strictly.
    ///
    /// # Errors
    /// A worded reason when `v` is not `{harness?: <name>, labels?: [<label>…]}`.
    pub fn parse(v: &Value) -> Result<Self, String> {
        let Some(map) = v.as_object() else {
            return Err("`requires:` is a map with `harness` and/or `labels`".to_owned());
        };
        let mut out = Self::default();
        for (key, value) in map {
            match key.as_str() {
                "harness" => match value.as_str().map(str::trim) {
                    Some(h) if !h.is_empty() && is_token(h) => out.harness = Some(h.to_owned()),
                    _ => return Err("`requires.harness` is one harness name".to_owned()),
                },
                "labels" => {
                    let Some(items) = value.as_array() else {
                        return Err("`requires.labels` is a list of labels".to_owned());
                    };
                    for item in items {
                        match item.as_str().map(str::trim) {
                            Some(l) if is_label(l) => out.labels.push(l.to_owned()),
                            _ => {
                                return Err(format!(
                                    "`requires.labels` entries are labels such as `site:muc` \
                                     (no spaces or commas, at most {MAX_LABEL_LEN} characters)"
                                ));
                            }
                        }
                    }
                }
                other => {
                    return Err(format!(
                        "`requires:` knows only `harness` and `labels`, not `{other}`"
                    ));
                }
            }
        }
        Ok(out)
    }

    /// The requirement a frontmatter or provenance value declares: `None`
    /// when absent or null, an [`invalid`](Self::invalid) one when malformed.
    #[must_use]
    pub fn declared(v: Option<&Value>) -> Option<Self> {
        let v = v.filter(|v| !v.is_null())?;
        Some(Self::parse(v).unwrap_or(Self {
            invalid: true,
            ..Self::default()
        }))
    }

    /// Both requirements at once: the event's `provenance.requires` on top of
    /// its skill's. It can only narrow: labels add up, and two different
    /// harnesses are satisfied by nobody (a run has one harness).
    #[must_use]
    pub fn and(self, other: Option<Self>) -> Self {
        let Some(other) = other else {
            return self;
        };
        let mut labels = self.labels;
        for l in other.labels {
            if !labels.contains(&l) {
                labels.push(l);
            }
        }
        let conflict = matches!((&self.harness, &other.harness), (Some(a), Some(b)) if a != b);
        Self {
            harness: self.harness.or(other.harness),
            labels,
            invalid: self.invalid || other.invalid || conflict,
        }
    }

    /// Whether a runner offering `harnesses` and carrying `labels` may take the work.
    #[must_use]
    pub fn satisfied_by<H: AsRef<str>, L: AsRef<str>>(
        &self,
        harnesses: &[H],
        labels: &[L],
    ) -> bool {
        !self.invalid
            && self
                .harness
                .as_deref()
                .is_none_or(|h| harnesses.iter().any(|x| x.as_ref() == h))
            && self
                .labels
                .iter()
                .all(|l| labels.iter().any(|x| x.as_ref() == l))
    }
}

/// Parse `ESCUREL_RUNNER_LABELS` (a comma list) into labels.
///
/// Rejects reserved runner-managed prefixes (`runner:*` and `ledger:*`) so an
/// operator cannot spoof another runner's identity or ledger label.
///
/// # Errors
/// The first entry that is not a label or uses a reserved prefix.
pub fn parse_label_list(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if !is_label(part) {
            return Err(format!(
                "`{part}` is not a label (no spaces, at most {MAX_LABEL_LEN} characters)"
            ));
        }
        if is_reserved_operator_label(part) {
            return Err(format!(
                "`{part}` uses a reserved label prefix (`{RUNNER_LABEL_PREFIX}` and \
                 `{LEDGER_LABEL_PREFIX}` are managed automatically by the runner)"
            ));
        }
        if !out.iter().any(|l| l == part) {
            out.push(part.to_owned());
        }
    }
    Ok(out)
}

/// The instance slug a runner id registers under: `[a-z0-9-]`, so a default
/// id such as `host:1234` still names one page.
#[must_use]
pub fn runtime_slug(runner_id: &str) -> String {
    let mut slug = String::with_capacity(runner_id.len());
    for c in runner_id.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "runner".to_owned()
    } else {
        slug.to_owned()
    }
}

/// The page a runner registers as.
#[must_use]
pub fn runtime_page_id(runner_id: &str) -> String {
    format!(
        "markdown/instances/{RUNTIME_SKILL}/{}.md",
        runtime_slug(runner_id)
    )
}

/// A live claim lease on an event (`claim_event` / `renew_claim`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EventClaim {
    /// Who holds it: the runner's token `sub`, `#<holder_id>` when it sent one.
    pub holder: String,
    /// RFC 3339: when the lease lapses unless renewed.
    pub expires_at: String,
}

/// `claim_event` / `renew_claim` arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ClaimEventRequest {
    pub event_id: String,
    /// Lease length in seconds; 0 sends nothing (the gateway default).
    pub lease_secs: u64,
    /// Qualifies the holder, so replicas sharing one credential still
    /// exclude each other; the runner sends its ledger's stable identity.
    /// Empty sends nothing.
    pub holder_id: String,
}

/// `claim_event` / `renew_claim` result. `claimed` is `renewed` for a renew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ClaimEventResponse {
    pub event_id: String,
    /// The caller holds the lease now.
    #[serde(alias = "renewed")]
    pub claimed: bool,
    /// The current holder (the caller when `claimed`); `None` when nobody
    /// holds it (a processed event).
    pub holder: Option<String>,
    pub expires_at: Option<String>,
    /// The event is already processed: nothing left to claim.
    pub processed: bool,
}

/// One harness a runtime offers, with the CLI version its probe read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuntimeHarness {
    pub name: String,
    /// `<cli> --version`, first line; `None` for an in-process harness or a
    /// probe that failed.
    pub version: Option<String>,
    /// Whether the runner can run this harness: `false` when its CLI's probe
    /// failed, and the runner then takes no work that `requires:` it. A page
    /// written before this field existed reads `true`.
    pub available: bool,
    /// Why the probe failed (admin view only), when `available` is `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe_error: Option<String>,
    /// Whether a live run on this harness takes a human's message
    /// (`inject_into_run`), as the harness itself declares it. `None` on a
    /// page an older runner wrote: unknown, not "no" — an inject there is
    /// still answered by the runner (`unsupported` when it cannot).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_inject: Option<bool>,
    /// Per-harness configured default model (visible to all callers; `None`
    /// means CLI default or older runner page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    /// Thinking levels supported by this harness on this runner (`Some([])` =
    /// none; `None` = older runner / unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_levels: Option<Vec<ThinkingLevel>>,
}

impl Default for RuntimeHarness {
    fn default() -> Self {
        Self {
            name: String::new(),
            version: None,
            available: true,
            probe_error: None,
            supports_inject: None,
            default_model: None,
            thinking_levels: None,
        }
    }
}

/// One registered runtime as `list_runtimes` reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RuntimeInfo {
    pub runner_id: String,
    /// Operator-friendly display name (`ESCUREL_RUNNER_NAME`); UI falls back
    /// to formatted `runner_id` when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub page_id: String,
    /// Explicit default harness (`ESCUREL_RUNNER_HARNESS`); older pages omit
    /// it and clients fall back to `harnesses[0].name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_harness: Option<String>,
    /// Runner default thinking level (`ESCUREL_RUNNER_THINKING`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_thinking: Option<ThinkingLevel>,
    /// Whether this runner runs in `ESCUREL_RUNNER_EXCLUSIVE=true` mode.
    pub exclusive: bool,
    /// Models permitted by `ESCUREL_RUNNER_MODEL_ALLOW`: `None` = older runner
    /// / unknown, `Some(["*"])` = any model, `Some([...])` = explicit list,
    /// `Some([])` = locked to default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_models: Option<Vec<String>>,
    pub harnesses: Vec<RuntimeHarness>,
    pub labels: Vec<String>,
    pub max_concurrent: Option<u64>,
    /// The holder string this runner's claim leases carry (`claim_event`),
    /// so a reader can say which runtime holds an event.
    pub claim_holder: Option<String>,
    /// `online` | `stale` | `stopped` | `unknown` (no status record).
    pub status: String,
    /// RFC 3339: the runner's last status report.
    pub last_seen: Option<String>,
    /// Seconds since `last_seen`.
    pub age_s: Option<u64>,
    /// The age past which the runtime reads `stale` (3 x its reporting interval).
    pub stale_after_s: Option<u64>,
    /// The runner's own version and run counts, from its status record.
    pub version: Option<String>,
    pub live_runs: u64,
    /// The built-in role the runner's credential holds (`admin` | `runner`,
    /// #828), from its status record; `None` before it has said.
    pub role: Option<String>,
}

/// `list_runtimes` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ListRuntimesResponse {
    pub runtimes: Vec<RuntimeInfo>,
}

fn is_token(s: &str) -> bool {
    s.len() <= MAX_LABEL_LEN
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn is_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_LABEL_LEN
        && s.chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && c != ',' && c != '"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_harness_from_an_older_page_reads_available() {
        let h: RuntimeHarness =
            serde_json::from_value(serde_json::json!({ "name": "codex", "version": null }))
                .unwrap();
        assert!(h.available);
        assert_eq!(h.probe_error, None);
    }

    #[test]
    fn an_events_requirement_only_narrows_its_skills() {
        let skill = Requires {
            labels: vec!["has:sap-gui".into()],
            ..Requires::default()
        };
        let both = skill.clone().and(Some(Requires {
            labels: vec!["site:hq".into()],
            ..Requires::default()
        }));
        assert_eq!(both.labels, ["has:sap-gui", "site:hq"]);
        assert!(!both.satisfied_by(&["echo"], &["has:sap-gui"]));
        let loosened = skill.clone().and(Some(Requires::default()));
        assert!(
            !loosened.satisfied_by(&["echo"], &[] as &[&str]),
            "an empty one loosens nothing"
        );
        let two = Requires {
            harness: Some("claude".into()),
            ..Requires::default()
        }
        .and(Some(Requires {
            harness: Some("codex".into()),
            ..Requires::default()
        }));
        assert!(!two.satisfied_by(&["claude", "codex"], &[] as &[&str]));
        assert_eq!(skill.clone().and(None), skill);
    }
    use serde_json::json;

    #[test]
    fn a_requirement_is_met_only_by_the_harness_and_every_label() {
        let r = Requires::parse(&json!({"harness": "codex", "labels": ["site:muc"]})).unwrap();
        assert!(r.satisfied_by(&["echo", "codex"], &["site:muc", "has:x"]));
        assert!(!r.satisfied_by(&["echo"], &["site:muc"]));
        assert!(!r.satisfied_by(&["codex"], &["site:hq"]));
        assert!(Requires::default().satisfied_by::<&str, &str>(&[], &[]));
    }

    #[test]
    fn a_malformed_requirement_is_kept_and_met_by_nobody() {
        for bad in [
            json!("codex"),
            json!({"harness": ""}),
            json!({"labels": "site:muc"}),
            json!({"labels": ["two words"]}),
            json!({"label": ["x"]}),
        ] {
            assert!(Requires::parse(&bad).is_err(), "{bad}");
            let r = Requires::declared(Some(&bad)).unwrap();
            assert!(r.invalid, "{bad}");
            assert!(!r.satisfied_by(&["echo"], &["x"]), "{bad}");
        }
        assert_eq!(Requires::declared(None), None);
        assert_eq!(Requires::declared(Some(&Value::Null)), None);
    }

    #[test]
    fn labels_and_slugs() {
        assert_eq!(
            parse_label_list(" site:muc, has:sap-gui,,site:muc ").unwrap(),
            vec!["site:muc", "has:sap-gui"]
        );
        assert!(parse_label_list("a b").is_err());
        assert_eq!(runtime_slug("laptop.local:4242"), "laptop-local-4242");
        assert_eq!(runtime_slug("::"), "runner");
        assert_eq!(
            runtime_page_id("B"),
            "markdown/instances/escurel-runtime/b.md".to_owned()
        );
    }

    #[test]
    fn thinking_level_parses_canonical_set_and_rejects_others() {
        for (raw, want) in [
            ("low", ThinkingLevel::Low),
            (" MEDIUM ", ThinkingLevel::Medium),
            ("High", ThinkingLevel::High),
            ("max", ThinkingLevel::Max),
        ] {
            assert_eq!(ThinkingLevel::parse(raw), Some(want), "{raw}");
            assert_eq!(want.to_string(), want.as_str());
            assert_eq!(
                serde_json::to_value(want).unwrap(),
                serde_json::json!(want.as_str())
            );
            assert_eq!(
                serde_json::from_value::<ThinkingLevel>(serde_json::json!(want.as_str())).unwrap(),
                want
            );
        }
        for bad in ["", "off", "none", "xhigh", "minimal", "turbo"] {
            assert_eq!(ThinkingLevel::parse(bad), None, "{bad}");
            assert!(
                serde_json::from_value::<ThinkingLevel>(serde_json::json!(bad)).is_err(),
                "{bad}"
            );
        }
        assert_eq!(
            harness_thinking_levels("claude"),
            &[
                ThinkingLevel::Low,
                ThinkingLevel::Medium,
                ThinkingLevel::High,
                ThinkingLevel::Max
            ]
        );
        assert_eq!(
            harness_thinking_levels("codex"),
            &[
                ThinkingLevel::Low,
                ThinkingLevel::Medium,
                ThinkingLevel::High,
                ThinkingLevel::Max
            ]
        );
        assert_eq!(
            harness_thinking_levels("agy"),
            &[
                ThinkingLevel::Low,
                ThinkingLevel::Medium,
                ThinkingLevel::High,
                ThinkingLevel::Max
            ]
        );
        for h in [
            "gemini",
            "gemini-vertex",
            "alibaba",
            "hetzner",
            "openai-compatible",
        ] {
            assert_eq!(
                harness_thinking_levels(h),
                &[
                    ThinkingLevel::Low,
                    ThinkingLevel::Medium,
                    ThinkingLevel::High
                ],
                "{h}"
            );
        }
        for h in ["echo", "muse", "delegate", "unknown"] {
            assert!(harness_thinking_levels(h).is_empty(), "{h}");
        }
    }

    #[test]
    fn runner_identity_label_is_bounded_and_reserved_prefixes_are_rejected_for_operators() {
        assert_eq!(runner_identity_label("MacBook Air"), "runner:macbook-air");
        assert_eq!(
            runner_identity_label("laptop.local:4242"),
            "runner:laptop-local-4242"
        );
        let long_id = "a".repeat(120);
        let label = runner_identity_label(&long_id);
        assert_eq!(label.len(), MAX_LABEL_LEN);
        assert!(label.starts_with("runner:"));
        assert!(is_label(&label));

        for reserved in [
            "runner:other",
            "RUNNER:other",
            "ledger:abc",
            "Ledger:abc",
            "site:muc, runner:spoof",
        ] {
            assert!(
                parse_label_list(reserved).is_err(),
                "must reject operator label {reserved}"
            );
        }
        // `Requires::parse` still accepts `runner:<slug>` and `ledger:<id>` for targeting.
        let r = Requires::parse(&json!({ "labels": ["runner:macbook-air", "ledger:abc"] }))
            .expect("requires accepts reserved identity labels");
        assert_eq!(r.labels, vec!["runner:macbook-air", "ledger:abc"]);
    }

    #[test]
    fn valid_model_id_enforces_length_and_charset() {
        assert!(is_valid_model_id("opus"));
        assert!(is_valid_model_id("claude-opus-4-6@2026:v1/foo_bar.1"));
        assert!(is_valid_model_id(&"a".repeat(128)));
        assert!(!is_valid_model_id(""));
        assert!(!is_valid_model_id(&"a".repeat(129)));
        assert!(!is_valid_model_id("claude opus"));
        assert!(!is_valid_model_id("model\nnewline"));
        assert!(!is_valid_model_id("model;rm"));
    }

    #[test]
    fn direct_manual_pin_enforces_every_guard_condition() {
        let own = "runner:macbook-air";
        // Direct human manual pin to this runner -> true.
        assert!(is_direct_manual_pin(
            &json!({
                "captured_by": "alice",
                "manual": { "mode": "run", "requested_by": "alice" },
                "requires": { "labels": ["runner:macbook-air"] }
            }),
            own
        ));
        // Non-manual event carrying runner:<slug> -> false.
        assert!(!is_direct_manual_pin(
            &json!({
                "captured_by": "alice",
                "requires": { "labels": ["runner:macbook-air"] }
            }),
            own
        ));
        // Manual without server-stamped requested_by -> false.
        assert!(!is_direct_manual_pin(
            &json!({
                "manual": { "mode": "run" },
                "requires": { "labels": ["runner:macbook-air"] }
            }),
            own
        ));
        // Manual with captured_via (agent run or bridge) -> false.
        assert!(!is_direct_manual_pin(
            &json!({
                "captured_by": "alice",
                "captured_via": "bridge:msteams",
                "manual": { "mode": "run", "requested_by": "alice" },
                "requires": { "labels": ["runner:macbook-air"] }
            }),
            own
        ));
        assert!(!is_direct_manual_pin(
            &json!({
                "captured_by": "alice",
                "captured_via": "escurel-runner",
                "manual": { "mode": "run", "requested_by": "alice" },
                "requires": { "labels": ["runner:macbook-air"] }
            }),
            own
        ));
        // Agent principal as requested_by -> false.
        assert!(!is_direct_manual_pin(
            &json!({
                "captured_by": "agent:scribe",
                "manual": { "mode": "run", "requested_by": "agent:scribe" },
                "requires": { "labels": ["runner:macbook-air"] }
            }),
            own
        ));
        // Auto-routed manual trigger (no runner:<own-slug>) -> false.
        assert!(!is_direct_manual_pin(
            &json!({
                "captured_by": "alice",
                "manual": { "mode": "run", "requested_by": "alice" },
                "requires": { "harness": "claude" }
            }),
            own
        ));
        // Pinned to a DIFFERENT runner -> false.
        assert!(!is_direct_manual_pin(
            &json!({
                "captured_by": "alice",
                "manual": { "mode": "run", "requested_by": "alice" },
                "requires": { "labels": ["runner:linux-bigfox"] }
            }),
            own
        ));
    }

    #[test]
    fn runtime_info_and_harness_additive_fields_round_trip_and_stay_backwards_compatible() {
        let legacy: RuntimeInfo = serde_json::from_value(json!({
            "runner_id": "old",
            "page_id": "markdown/instances/escurel-runtime/old.md",
            "harnesses": [{ "name": "echo", "version": null }],
            "labels": [],
            "status": "online"
        }))
        .unwrap();
        assert_eq!(legacy.display_name, None);
        assert_eq!(legacy.default_harness, None);
        assert_eq!(legacy.default_thinking, None);
        assert!(!legacy.exclusive);
        assert_eq!(legacy.allowed_models, None);
        assert_eq!(legacy.harnesses[0].default_model, None);
        assert_eq!(legacy.harnesses[0].thinking_levels, None);

        let full = RuntimeInfo {
            runner_id: "air".into(),
            display_name: Some("MacBook Air".into()),
            default_harness: Some("claude".into()),
            default_thinking: Some(ThinkingLevel::High),
            exclusive: true,
            allowed_models: Some(vec!["*".into()]),
            harnesses: vec![RuntimeHarness {
                name: "claude".into(),
                default_model: Some("opus".into()),
                thinking_levels: Some(vec![ThinkingLevel::Low, ThinkingLevel::Max]),
                ..RuntimeHarness::default()
            }],
            ..RuntimeInfo::default()
        };
        let encoded = serde_json::to_value(&full).unwrap();
        assert_eq!(encoded["display_name"], "MacBook Air");
        assert_eq!(encoded["default_harness"], "claude");
        assert_eq!(encoded["default_thinking"], "high");
        assert_eq!(encoded["exclusive"], true);
        assert_eq!(encoded["allowed_models"], json!(["*"]));
        assert_eq!(encoded["harnesses"][0]["default_model"], "opus");
        assert_eq!(
            encoded["harnesses"][0]["thinking_levels"],
            json!(["low", "max"])
        );
        assert_eq!(
            serde_json::from_value::<RuntimeInfo>(encoded).unwrap(),
            full
        );
    }
}
