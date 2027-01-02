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

/// Action Desktop startup should take to synchronize reachability and supervision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupReachabilityAction {
    NotPaired,
    Off,
    /// Start Desktop's supervised `escurel gateway link`, first stopping any unmanaged
    /// external `gateway/link.pid` when `take_over_external == true`.
    StartSupervised {
        take_over_external: bool,
    },
}

/// Plan Desktop startup supervision so an unmanaged external `escurel gateway link`
/// is cleanly taken over under Desktop supervision when `reachable_from_phone == true`.
#[must_use]
pub fn plan_startup_reachability(
    paired: bool,
    reachable_from_phone: bool,
    external_link_running: bool,
) -> StartupReachabilityAction {
    if !paired {
        StartupReachabilityAction::NotPaired
    } else if !reachable_from_phone {
        StartupReachabilityAction::Off
    } else {
        StartupReachabilityAction::StartSupervised {
            take_over_external: external_link_running,
        }
    }
}

/// Verify strictly that a process argv belongs to `escurel gateway link` so we never
/// signal an unrelated recycled PID recorded in a stale `gateway/link.pid`.
#[cfg(not(mobile))]
#[must_use]
pub fn cmdline_is_gateway_link(argv: &[String]) -> bool {
    let Some(first) = argv.first() else {
        return false;
    };
    let base = Path::new(first)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = base.strip_suffix(".exe").unwrap_or(&base);
    let exe_is_escurel = stem == "escurel" || stem.starts_with("escurel-");
    let has_gateway_link = argv.windows(2).any(|w| w[0] == "gateway" && w[1] == "link");
    exe_is_escurel && has_gateway_link
}

#[cfg(not(mobile))]
fn pid_is_alive(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            && let Some(after_comm) = stat.rsplit_once(')').map(|(_, rest)| rest)
            && matches!(after_comm.split_whitespace().next(), Some("Z" | "X"))
        {
            return false;
        }
    }
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        let filter = format!("PID eq {pid}");
        let needle = format!(",\"{pid}\",");
        let mut cmd = std::process::Command::new("tasklist");
        crate::cli_bridge::configure_no_window(&mut cmd);
        cmd.args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .stderr(std::process::Stdio::null())
            .output()
            .is_ok_and(|out| {
                out.status.success() && String::from_utf8_lossy(&out.stdout).contains(&needle)
            })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

#[cfg(not(mobile))]
fn process_is_verified_gateway_link(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
            return false;
        };
        let argv: Vec<String> = raw
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        cmdline_is_gateway_link(&argv)
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        let Ok(out) = std::process::Command::new("ps")
            .args(["-ww", "-o", "args=", "-p", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .output()
        else {
            return false;
        };
        if !out.status.success() {
            return false;
        }
        let line = String::from_utf8_lossy(&out.stdout);
        let argv: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        cmdline_is_gateway_link(&argv)
    }
    #[cfg(windows)]
    {
        let filter = format!("PID eq {pid}");
        let mut cmd = std::process::Command::new("tasklist");
        crate::cli_bridge::configure_no_window(&mut cmd);
        let Ok(out) = cmd
            .args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .stderr(std::process::Stdio::null())
            .output()
        else {
            return false;
        };
        if !out.status.success() {
            return false;
        }
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        let needle = format!(",\"{pid}\",");
        text.contains(&needle) && text.contains("\"escurel.exe\"")
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

#[cfg(not(mobile))]
fn remove_pid_file_if_matches(pid_file: &Path, expected_pid: u32) {
    if let Ok(raw) = std::fs::read_to_string(pid_file)
        && raw.trim().parse::<u32>().ok() == Some(expected_pid)
    {
        let _ = std::fs::remove_file(pid_file);
    }
}

/// Safely terminate any live unmanaged `escurel gateway link` process recorded in
/// `<data_dir>/gateway/link.pid`, verifying process identity first so an unrelated
/// recycled PID is never signalled.
#[cfg(not(mobile))]
pub fn stop_external_link_pid(data_dir: &Path) -> bool {
    let pid_file = data_dir.join("gateway").join("link.pid");
    stop_external_link_pid_file(&pid_file)
}

/// Lower-level helper for [`stop_external_link_pid`] operating on an explicit `link.pid` path.
#[cfg(not(mobile))]
pub fn stop_external_link_pid_file(pid_file: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(pid_file) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        let _ = std::fs::remove_file(pid_file);
        return false;
    };
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    if !pid_is_alive(pid) {
        remove_pid_file_if_matches(pid_file, pid);
        return false;
    }
    if !process_is_verified_gateway_link(pid) {
        // Stale pid file pointing at a recycled unrelated process: refuse to kill it!
        remove_pid_file_if_matches(pid_file, pid);
        return false;
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        for _ in 0..40 {
            if !pid_is_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if pid_is_alive(pid) && process_is_verified_gateway_link(pid) {
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &pid.to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            for _ in 0..10 {
                if !pid_is_alive(pid) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("taskkill");
        crate::cli_bridge::configure_no_window(&mut cmd);
        let _ = cmd
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        for _ in 0..40 {
            if !pid_is_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    remove_pid_file_if_matches(pid_file, pid);
    true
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

    #[test]
    fn startup_reachability_plan_takes_over_unmanaged_external_link_when_reachable() {
        assert_eq!(
            plan_startup_reachability(false, true, true),
            StartupReachabilityAction::NotPaired
        );
        assert_eq!(
            plan_startup_reachability(true, false, true),
            StartupReachabilityAction::Off
        );
        assert_eq!(
            plan_startup_reachability(true, true, false),
            StartupReachabilityAction::StartSupervised {
                take_over_external: false
            }
        );
        assert_eq!(
            plan_startup_reachability(true, true, true),
            StartupReachabilityAction::StartSupervised {
                take_over_external: true
            }
        );
    }

    #[cfg(not(mobile))]
    #[test]
    fn cmdline_is_gateway_link_strictly_matches_escurel_gateway_link() {
        let ok1 = vec![
            "/usr/local/bin/escurel".to_owned(),
            "gateway".to_owned(),
            "link".to_owned(),
        ];
        assert!(cmdline_is_gateway_link(&ok1));

        let ok2 = vec![
            "escurel.exe".to_owned(),
            "--config".to_owned(),
            "C:\\cfg.toml".to_owned(),
            "gateway".to_owned(),
            "link".to_owned(),
            "--ca-bundle".to_owned(),
            "ca.pem".to_owned(),
        ];
        assert!(cmdline_is_gateway_link(&ok2));

        let bad_sleep = vec!["/bin/sleep".to_owned(), "30".to_owned()];
        assert!(!cmdline_is_gateway_link(&bad_sleep));

        let bad_editor = vec![
            "/usr/bin/vim".to_owned(),
            "escurel".to_owned(),
            "gateway".to_owned(),
            "link".to_owned(),
        ];
        assert!(!cmdline_is_gateway_link(&bad_editor));

        let bad_other_subcmd = vec!["/usr/local/bin/escurel".to_owned(), "status".to_owned()];
        assert!(!cmdline_is_gateway_link(&bad_other_subcmd));
    }

    #[cfg(all(unix, not(mobile)))]
    #[test]
    fn stop_external_link_pid_file_refuses_unrelated_pid_and_stops_verified_link() {
        use std::os::unix::process::CommandExt as _;

        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("link.pid");

        // 1) Unrelated `sleep 30` process MUST NOT be killed (recycled PID safety!).
        let mut unrelated = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        std::fs::write(&pid_file, unrelated.id().to_string()).unwrap();
        let stopped_unrelated = stop_external_link_pid_file(&pid_file);
        assert!(
            !stopped_unrelated,
            "must refuse to kill an unrelated process whose cmdline is not escurel gateway link"
        );
        assert!(
            unrelated.try_wait().unwrap().is_none(),
            "unrelated process must still be alive"
        );
        let _ = unrelated.kill();
        let _ = unrelated.wait();

        // 2) Verified `escurel gateway link` process MUST be stopped cleanly!
        // Use `sleep 30; true` so dash/sh does not implicitly `exec sleep 30` and overwrite argv[0].
        let mut fake_link = std::process::Command::new("sh")
            .arg0("escurel")
            .args(["-c", "sleep 30; true", "escurel", "gateway", "link"])
            .spawn()
            .expect("spawn verified escurel gateway link");
        std::fs::write(&pid_file, fake_link.id().to_string()).unwrap();
        let stopped_link = stop_external_link_pid_file(&pid_file);
        assert!(
            stopped_link,
            "must terminate verified external escurel gateway link PID"
        );
        let exit_status = fake_link.wait().expect("reap stopped link child");
        assert!(!exit_status.success() || !pid_file.exists());
        assert!(!pid_file.exists(), "link.pid must be cleaned up after stop");
    }
}
