//! Auto-connect policy, backoff schedule, and user-facing state labels for
//! keeping Escurel Desktop reachable from the user's phone via Cloud Gateway.
//!
//! Pure logic lives here so it can be thoroughly unit-tested without spawning
//! subprocesses or hitting the network.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const PREFS_FILENAME: &str = "gateway-reachability.json";
const BACKOFF_SECS: &[u64] = &[1, 2, 4, 8, 16, 30];
const MAX_ERROR_REASON_CHARS: usize = 120;
const MAX_TRAY_ERROR_CHARS: usize = 42;

/// Persisted user preference for `"Reachable from my phone"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachabilityPrefs {
    /// Enabled automatically after pairing; remembered across app restarts.
    pub reachable_from_phone: bool,
}

impl Default for ReachabilityPrefs {
    fn default() -> Self {
        Self {
            reachable_from_phone: true,
        }
    }
}

impl ReachabilityPrefs {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(PREFS_FILENAME);
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let path = data_dir.join(PREFS_FILENAME);
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| format!("serialize reachability prefs: {e}"))?;
        crate::outbox::write_atomic_0600(&path, &bytes)
    }
}

/// User-facing phone-reachability state (never uses the internal word "Relay").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReachabilityState {
    NotPaired,
    Off,
    Connecting { attempt: u32 },
    Connected,
    Error { reason: String },
}

impl ReachabilityState {
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::NotPaired => "Not connected".to_owned(),
            Self::Off => "Off".to_owned(),
            Self::Connecting { .. } => "Connecting…".to_owned(),
            Self::Connected => "Connected".to_owned(),
            Self::Error { reason } => {
                let clean = reason.trim();
                if clean.is_empty() {
                    "Error".to_owned()
                } else {
                    format!("Error: {clean}")
                }
            }
        }
    }

    #[must_use]
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected)
    }
}

/// Determine whether the supervised link should run right now.
#[must_use]
pub fn should_run_link(paired: bool, reachable_from_phone: bool) -> bool {
    paired && reachable_from_phone
}

/// Exponential reconnect delay (`1s → 2s → 4s → 8s → 16s → 30s` cap).
#[must_use]
pub fn reconnect_delay(consecutive_failures: u32) -> Duration {
    let idx = (consecutive_failures as usize).min(BACKOFF_SECS.len() - 1);
    Duration::from_secs(BACKOFF_SECS[idx])
}

/// Sanitize a user-facing error reason: collapse whitespace, drop control chars,
/// replace internal `"relay"` wording if present, and cap length.
#[must_use]
pub fn sanitize_error_reason(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let de_jargoned = cleaned
        .replace("outbound relay", "phone connection")
        .replace("Outbound relay", "Phone connection")
        .replace("relay", "connection")
        .replace("Relay", "Connection");
    if de_jargoned.chars().count() <= max_chars {
        de_jargoned
    } else if max_chars <= 1 {
        de_jargoned.chars().take(max_chars).collect()
    } else {
        let mut out: String = de_jargoned.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

/// Format a compact label suitable for the system tray menu item (`Phone: …`).
#[must_use]
pub fn format_tray_phone_label(state: &ReachabilityState) -> String {
    match state {
        ReachabilityState::Error { reason } => {
            let short = sanitize_error_reason(reason, MAX_TRAY_ERROR_CHARS);
            if short.is_empty() {
                "Error".to_owned()
            } else {
                format!("Error: {short}")
            }
        }
        other => other.label(),
    }
}

/// Structured events parsed from `escurel gateway link` stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkStderrEvent {
    Ready,
    Disconnected(String),
    FatalText(String),
    Ignored,
}

/// Parse a single stderr line emitted by `escurel gateway link`.
#[must_use]
pub fn parse_link_stderr_line(line: &str) -> LinkStderrEvent {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return LinkStderrEvent::Ignored;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
        && let Some(ev) = val.get("event").and_then(serde_json::Value::as_str)
    {
        return match ev {
            "ready" => LinkStderrEvent::Ready,
            "disconnected" => {
                let reason = val
                    .get("reason")
                    .and_then(serde_json::Value::as_str)
                    .map(|s| sanitize_error_reason(s, MAX_ERROR_REASON_CHARS))
                    .unwrap_or_default();
                LinkStderrEvent::Disconnected(reason)
            }
            "drain_error" | "clock_skew" | "trust_updated" | "proxy_resolved" => {
                LinkStderrEvent::Ignored
            }
            _ => LinkStderrEvent::Ignored,
        };
    }
    LinkStderrEvent::FatalText(sanitize_error_reason(trimmed, MAX_ERROR_REASON_CHARS))
}

/// Runtime state for the supervised desktop-to-gateway connection loop.
#[cfg(not(mobile))]
pub struct GatewaySupervisorState {
    pub stop_flag: Arc<AtomicBool>,
    pub generation: Arc<AtomicU64>,
    pub child: Arc<Mutex<Option<std::process::Child>>>,
    pub current_state: Arc<Mutex<ReachabilityState>>,
}

#[cfg(not(mobile))]
impl Default for GatewaySupervisorState {
    fn default() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            child: Arc::new(Mutex::new(None)),
            current_state: Arc::new(Mutex::new(ReachabilityState::NotPaired)),
        }
    }
}

#[cfg(not(mobile))]
impl GatewaySupervisorState {
    pub fn snapshot(&self) -> ReachabilityState {
        self.current_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or(ReachabilityState::NotPaired)
    }

    pub fn set_state(&self, next: ReachabilityState) {
        if let Ok(mut g) = self.current_state.lock() {
            *g = next;
        }
    }

    pub fn stop_and_kill(&self) {
        self.stop_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pref_is_reachable_after_pairing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(ReachabilityPrefs::load(dir.path()).reachable_from_phone);
    }

    #[test]
    fn pref_persists_when_turned_off() {
        let dir = tempfile::tempdir().unwrap();
        ReachabilityPrefs {
            reachable_from_phone: false,
        }
        .save(dir.path())
        .unwrap();
        assert!(!ReachabilityPrefs::load(dir.path()).reachable_from_phone);
    }

    #[test]
    fn should_run_requires_both_paired_and_switch_on() {
        assert!(!should_run_link(false, true));
        assert!(!should_run_link(true, false));
        assert!(!should_run_link(false, false));
        assert!(should_run_link(true, true));
    }

    #[test]
    fn reconnect_backoff_grows_and_caps_at_30s() {
        assert_eq!(reconnect_delay(0), Duration::from_secs(1));
        assert_eq!(reconnect_delay(1), Duration::from_secs(2));
        assert_eq!(reconnect_delay(2), Duration::from_secs(4));
        assert_eq!(reconnect_delay(3), Duration::from_secs(8));
        assert_eq!(reconnect_delay(4), Duration::from_secs(16));
        assert_eq!(reconnect_delay(5), Duration::from_secs(30));
        assert_eq!(reconnect_delay(99), Duration::from_secs(30));
    }

    #[test]
    fn user_facing_labels_never_use_internal_relay_jargon() {
        let all = [
            ReachabilityState::NotPaired,
            ReachabilityState::Off,
            ReachabilityState::Connecting { attempt: 1 },
            ReachabilityState::Connected,
            ReachabilityState::Error {
                reason: "network unreachable".to_owned(),
            },
        ];
        for st in all {
            let lbl = st.label();
            assert!(
                !lbl.to_lowercase().contains("relay"),
                "label must not contain 'relay': {lbl}"
            );
        }
        assert_eq!(ReachabilityState::Connected.label(), "Connected");
        assert_eq!(ReachabilityState::Off.label(), "Off");
        assert_eq!(
            ReachabilityState::Connecting { attempt: 2 }.label(),
            "Connecting…"
        );
        assert_eq!(
            ReachabilityState::Error {
                reason: "timeout".to_owned()
            }
            .label(),
            "Error: timeout"
        );
    }

    #[test]
    fn parses_link_stderr_json_and_plain_errors() {
        assert_eq!(
            parse_link_stderr_line(r#"{"event":"ready","session_id":"s1","bundle_version":1}"#),
            LinkStderrEvent::Ready
        );
        assert_eq!(
            parse_link_stderr_line(r#"{"event":"disconnected","reason":"gateway closed relay"}"#),
            LinkStderrEvent::Disconnected("gateway closed connection".to_owned())
        );
        assert_eq!(
            parse_link_stderr_line(r#"{"event":"drain_error","error":"boom"}"#),
            LinkStderrEvent::Ignored
        );
        assert_eq!(
            parse_link_stderr_line("Error:   network\nunreachable"),
            LinkStderrEvent::FatalText("Error: network unreachable".to_owned())
        );
    }

    #[test]
    fn tray_error_label_is_compact_and_free_of_relay_word() {
        let long_err = ReachabilityState::Error {
            reason: "outbound relay failed because the remote server timed out after waiting"
                .to_owned(),
        };
        let tray = format_tray_phone_label(&long_err);
        assert!(tray.starts_with("Error: "));
        assert!(!tray.to_lowercase().contains("relay"));
        assert!(tray.chars().count() <= "Error: ".len() + MAX_TRAY_ERROR_CHARS);
    }
}
