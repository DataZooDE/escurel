#![forbid(unsafe_code)]
//! Calm, fairyfly-inspired desktop notification policy, persistence, and OS dispatch.
//!
//! Keeps Escurel quiet while you work:
//! - suppresses all notifications while the main window is visible and focused
//! - ignores the initial 3s burst right after WebSocket connect/reconnect
//! - deduplicates repeated `event_id` / `run_id` frames with a bounded 512-entry cache
//! - coalesces Inbox bursts (30s cooldown) and drafts (15s cooldown)
//! - lets failed/dead-letter runs bypass the Inbox cooldown
//! - edge-triggers Sync and Daemon attention alerts and resets on recovery

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, Runtime};
use tauri_plugin_notification::NotificationExt as _;

use crate::cli_bridge::{DaemonState, DaemonStatus};
use crate::outbox::write_atomic_0600;
use crate::ws_push::{PushEventPayload, redact_bearer_tokens};

pub const PREFS_FILENAME: &str = "notification_prefs.json";
pub const STARTUP_GRACE: Duration = Duration::from_secs(3);
pub const INBOX_COOLDOWN: Duration = Duration::from_secs(30);
pub const APPROVAL_COOLDOWN: Duration = Duration::from_secs(15);
pub const RUNNER_FAILURE_COOLDOWN: Duration = Duration::from_secs(15);
pub const DEDUP_CAPACITY: usize = 512;
pub const MAX_TITLE_CHARS: usize = 64;
pub const MAX_BODY_CHARS: usize = 140;

fn default_true() -> bool {
    true
}

/// User preferences for desktop OS notifications, persisted atomically (`0600`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPrefs {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub inbox_items: bool,
    #[serde(default = "default_true")]
    pub runner_failures: bool,
    #[serde(default = "default_true")]
    pub sync_and_daemon: bool,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            inbox_items: true,
            runner_failures: true,
            sync_and_daemon: true,
        }
    }
}

/// Notification policy category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationCategory {
    Inbox,
    Approval,
    RunnerFailure,
    SyncAttention,
    DaemonAttention,
}

/// Sanitized OS notification payload emitted by [`NotificationEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPayload {
    pub category: NotificationCategory,
    pub title: String,
    pub body: String,
}

#[must_use]
pub fn prefs_path(data_dir: &Path) -> PathBuf {
    data_dir.join(PREFS_FILENAME)
}

/// Load notification preferences from `<data_dir>/notification_prefs.json`.
/// Missing, unreadable, or corrupt files safely fall back to [`NotificationPrefs::default`].
#[must_use]
pub fn load_prefs(data_dir: &Path) -> NotificationPrefs {
    let path = prefs_path(data_dir);
    let Ok(bytes) = std::fs::read(path) else {
        return NotificationPrefs::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Persist notification preferences atomically with `0600` permissions on Unix.
pub fn save_prefs(data_dir: &Path, prefs: &NotificationPrefs) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(prefs)
        .map_err(|e| format!("failed to serialize notification preferences: {e}"))?;
    write_atomic_0600(&prefs_path(data_dir), &bytes)
}

/// Sanitize notification text: strip control chars, collapse whitespace, drop raw JSON,
/// redact inline bearer tokens, and truncate to `max_chars`.
#[must_use]
pub fn sanitize_text(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    if (collapsed.starts_with('{') || collapsed.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(&collapsed).is_ok()
    {
        return String::new();
    }
    let redacted = redact_bearer_tokens(&collapsed);
    redacted.chars().take(max_chars).collect()
}

fn build_payload(
    category: NotificationCategory,
    title: &str,
    body: &str,
) -> Option<NotificationPayload> {
    let clean_title = sanitize_text(title, MAX_TITLE_CHARS);
    let clean_body = sanitize_text(body, MAX_BODY_CHARS);
    if clean_title.is_empty() && clean_body.is_empty() {
        return None;
    }
    Some(NotificationPayload {
        category,
        title: clean_title,
        body: clean_body,
    })
}

/// Pure, clock-injectable notification policy engine.
#[derive(Debug)]
pub struct NotificationEngine {
    inbox_cooldown: Duration,
    connected_at: Option<Instant>,
    seen_keys: HashSet<String>,
    seen_order: VecDeque<String>,
    last_inbox_sent: Option<Instant>,
    pending_inbox_count: usize,
    last_pending_inbox_title: Option<String>,
    last_approval_sent: Option<Instant>,
    last_runner_failure_sent: Option<Instant>,
    sync_alert_active: bool,
    daemon_was_running: bool,
    daemon_alert_active: bool,
    user_stopped_daemon: bool,
}

impl Default for NotificationEngine {
    fn default() -> Self {
        Self::with_inbox_cooldown(INBOX_COOLDOWN)
    }
}

impl NotificationEngine {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_inbox_cooldown(inbox_cooldown: Duration) -> Self {
        Self {
            inbox_cooldown,
            connected_at: None,
            seen_keys: HashSet::new(),
            seen_order: VecDeque::new(),
            last_inbox_sent: None,
            pending_inbox_count: 0,
            last_pending_inbox_title: None,
            last_approval_sent: None,
            last_runner_failure_sent: None,
            sync_alert_active: false,
            daemon_was_running: false,
            daemon_alert_active: false,
            user_stopped_daemon: false,
        }
    }

    /// Remaining time until buffered Inbox items become eligible for flush, if any are pending.
    #[must_use]
    pub fn remaining_inbox_cooldown(&self, now: Instant) -> Option<Duration> {
        if self.pending_inbox_count == 0 {
            return None;
        }
        Some(match self.last_inbox_sent {
            Some(last) => self
                .inbox_cooldown
                .saturating_sub(now.saturating_duration_since(last)),
            None => Duration::ZERO,
        })
    }

    /// Start the post-connect grace window to suppress initial WebSocket replay bursts.
    pub fn on_ws_connected(&mut self, now: Instant) {
        self.connected_at = Some(now);
    }

    /// Mark that the user explicitly requested daemon stop (suppresses next `Stopped` alert).
    pub fn mark_user_stop(&mut self) {
        self.user_stopped_daemon = true;
    }

    #[must_use]
    pub fn pending_inbox_count(&self) -> usize {
        self.pending_inbox_count
    }

    fn in_grace_window(&self, now: Instant) -> bool {
        self.connected_at
            .is_some_and(|t| now.saturating_duration_since(t) < STARTUP_GRACE)
    }

    fn record_dedup(&mut self, key: String) -> bool {
        if self.seen_keys.contains(&key) {
            return false;
        }
        if self.seen_keys.len() >= DEDUP_CAPACITY
            && let Some(oldest) = self.seen_order.pop_front()
        {
            self.seen_keys.remove(&oldest);
        }
        self.seen_order.push_back(key.clone());
        self.seen_keys.insert(key);
        true
    }

    fn clear_pending_inbox(&mut self) {
        self.pending_inbox_count = 0;
        self.last_pending_inbox_title = None;
    }

    fn is_draft_review_event(event: &PushEventPayload) -> bool {
        match event.label_skill.as_deref() {
            Some("escurel:draft") => true,
            Some("escurel:review") => event
                .title
                .as_deref()
                .is_some_and(|t| t.to_ascii_lowercase().contains("draft")),
            _ => false,
        }
    }

    fn is_internal_noise(event: &PushEventPayload) -> bool {
        matches!(
            event.label_skill.as_deref(),
            Some("escurel:triage-helper" | "escurel:run-control")
        )
    }

    fn cooldown_elapsed(last_sent: Option<Instant>, cooldown: Duration, now: Instant) -> bool {
        last_sent.is_none_or(|t| now.saturating_duration_since(t) >= cooldown)
    }

    /// Flush coalesced Inbox items once the cooldown has elapsed.
    pub fn flush_pending_inbox(
        &mut self,
        prefs: &NotificationPrefs,
        window_focused: bool,
        now: Instant,
    ) -> Option<NotificationPayload> {
        if window_focused {
            self.clear_pending_inbox();
            return None;
        }
        if !prefs.enabled || !prefs.inbox_items || self.pending_inbox_count == 0 {
            return None;
        }
        if !Self::cooldown_elapsed(self.last_inbox_sent, self.inbox_cooldown, now) {
            return None;
        }
        let count = self.pending_inbox_count;
        let single_title = self.last_pending_inbox_title.take();
        self.pending_inbox_count = 0;
        self.last_inbox_sent = Some(now);
        let body = if count > 1 {
            format!("{count} new items in Inbox")
        } else {
            single_title
                .as_deref()
                .map(|t| sanitize_text(t, MAX_BODY_CHARS))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "A new item arrived in your Inbox.".to_owned())
        };
        build_payload(NotificationCategory::Inbox, "New in Escurel Inbox", &body)
    }

    /// Evaluate an incoming WebSocket push event against the calm notification policy.
    pub fn on_push_event(
        &mut self,
        event: &PushEventPayload,
        prefs: &NotificationPrefs,
        window_focused: bool,
        now: Instant,
    ) -> Option<NotificationPayload> {
        if window_focused {
            self.clear_pending_inbox();
        }
        if self.in_grace_window(now) {
            return None;
        }
        if event.kind != "event" {
            return None;
        }

        // Sync attention: edge-triggered healthy -> conflict/auth_required/error.
        if event.label_skill.as_deref() == Some("escurel:sync") {
            let sync_state = event.sync_state.as_deref().unwrap_or_default();
            return match sync_state {
                "synced" | "healthy" | "ok" => {
                    self.sync_alert_active = false;
                    None
                }
                "conflict" | "auth_required" | "error" => {
                    if self.sync_alert_active {
                        return None;
                    }
                    self.sync_alert_active = true;
                    if !prefs.enabled || !prefs.sync_and_daemon || window_focused {
                        return None;
                    }
                    let body = match sync_state {
                        "conflict" => "Sync conflict detected — open Escurel to resolve",
                        "auth_required" => "Sync sign-in required — reconnect your account",
                        _ => "Sync encountered an error — check Sync status",
                    };
                    build_payload(
                        NotificationCategory::SyncAttention,
                        "Sync needs attention",
                        body,
                    )
                }
                _ => None,
            };
        }

        // Runner failure: only terminal failed/dead_letter run-finished; independent cooldown.
        if event.label_skill.as_deref() == Some("escurel:run") {
            let is_failed_terminal = event.title.as_deref() == Some("run-finished")
                && matches!(event.run_outcome.as_deref(), Some("failed" | "dead_letter"));
            if !is_failed_terminal {
                return None;
            }
            let dedup_key = event
                .run_id
                .as_deref()
                .map(|id| format!("run_fail:{id}"))
                .or_else(|| event.event_id.as_deref().map(|id| format!("ev:{id}")));
            if let Some(key) = dedup_key
                && !self.record_dedup(key)
            {
                return None;
            }
            if !prefs.enabled || !prefs.runner_failures || window_focused {
                return None;
            }
            if !Self::cooldown_elapsed(self.last_runner_failure_sent, RUNNER_FAILURE_COOLDOWN, now)
            {
                return None;
            }
            self.last_runner_failure_sent = Some(now);
            let body = event
                .run_error_summary
                .as_deref()
                .map(|s| sanitize_text(s, MAX_BODY_CHARS))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "A background run failed. Open Escurel for details.".to_owned());
            return build_payload(
                NotificationCategory::RunnerFailure,
                "Runner run failed",
                &body,
            );
        }

        if Self::is_internal_noise(event) {
            return None;
        }

        // Approval needed (draft review events).
        if Self::is_draft_review_event(event) {
            if let Some(ev_id) = event.event_id.as_deref()
                && !self.record_dedup(format!("ev:{ev_id}"))
            {
                return None;
            }
            if !prefs.enabled || !prefs.inbox_items || window_focused {
                return None;
            }
            if !Self::cooldown_elapsed(self.last_approval_sent, APPROVAL_COOLDOWN, now) {
                return None;
            }
            self.last_approval_sent = Some(now);
            let clean_title = event
                .title
                .as_deref()
                .map(|t| sanitize_text(t, MAX_BODY_CHARS))
                .filter(|s| !s.is_empty());
            let body = match clean_title {
                Some(t) => format!("Draft ready to review: {t}"),
                None => "A draft is ready for your review.".to_owned(),
            };
            return build_payload(NotificationCategory::Approval, "Approval needed", &body);
        }

        // Ignore generic system bookkeeping events for the Inbox bucket.
        if event.event_kind.as_deref() == Some("system") {
            return None;
        }

        // New Inbox items: deduped and coalesced with a 30s cooldown.
        if let Some(ev_id) = event.event_id.as_deref()
            && !self.record_dedup(format!("ev:{ev_id}"))
        {
            return None;
        }
        if !prefs.enabled || !prefs.inbox_items || window_focused {
            return None;
        }

        let clean_title = event
            .title
            .as_deref()
            .map(|t| sanitize_text(t, MAX_BODY_CHARS))
            .filter(|s| !s.is_empty());

        if !Self::cooldown_elapsed(self.last_inbox_sent, self.inbox_cooldown, now) {
            self.pending_inbox_count = self.pending_inbox_count.saturating_add(1);
            self.last_pending_inbox_title = clean_title;
            return None;
        }

        let total = self.pending_inbox_count.saturating_add(1);
        self.clear_pending_inbox();
        self.last_inbox_sent = Some(now);
        let body = if total > 1 {
            format!("{total} new items in Inbox")
        } else {
            clean_title.unwrap_or_else(|| "A new item arrived in your Inbox.".to_owned())
        };
        build_payload(NotificationCategory::Inbox, "New in Escurel Inbox", &body)
    }

    /// Evaluate daemon status transitions (edge-triggered `Running` -> `Stale` / unexpected `Stopped`).
    pub fn on_daemon_status(
        &mut self,
        status: Option<&DaemonStatus>,
        prefs: &NotificationPrefs,
        window_focused: bool,
        _now: Instant,
    ) -> Option<NotificationPayload> {
        let st = status?;
        match st.state {
            DaemonState::Running => {
                self.daemon_was_running = true;
                self.daemon_alert_active = false;
                self.user_stopped_daemon = false;
                None
            }
            DaemonState::Stale => {
                if !self.daemon_was_running || self.daemon_alert_active {
                    return None;
                }
                self.daemon_alert_active = true;
                if !prefs.enabled || !prefs.sync_and_daemon || window_focused {
                    return None;
                }
                build_payload(
                    NotificationCategory::DaemonAttention,
                    "Escurel daemon needs restart",
                    "Local daemon lock is stale — open Escurel to restart",
                )
            }
            DaemonState::Stopped => {
                if !self.daemon_was_running || self.daemon_alert_active || self.user_stopped_daemon
                {
                    return None;
                }
                self.daemon_alert_active = true;
                if !prefs.enabled || !prefs.sync_and_daemon || window_focused {
                    return None;
                }
                build_payload(
                    NotificationCategory::DaemonAttention,
                    "Escurel daemon stopped",
                    "Local daemon stopped unexpectedly — open Escurel to restart",
                )
            }
        }
    }
}

#[derive(Default)]
struct ManagerState {
    engine: NotificationEngine,
    prefs: NotificationPrefs,
    initialized: bool,
    flush_timer_armed: bool,
    armed_timer_count: usize,
}

/// Managed Tauri state coordinating notification policy, preferences, and OS dispatch.
pub struct NotificationManager {
    inner: Arc<Mutex<ManagerState>>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
}

impl Default for NotificationManager {
    fn default() -> Self {
        Self::with_inbox_cooldown(INBOX_COOLDOWN)
    }
}

impl Drop for NotificationManager {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

impl NotificationManager {
    /// Construct a manager with a custom Inbox cooldown (primarily for deterministic async tests).
    #[must_use]
    pub fn with_inbox_cooldown(inbox_cooldown: Duration) -> Self {
        let (shutdown_tx, _rx) = tokio::sync::watch::channel(false);
        Self {
            inner: Arc::new(Mutex::new(ManagerState {
                engine: NotificationEngine::with_inbox_cooldown(inbox_cooldown),
                prefs: NotificationPrefs::default(),
                initialized: false,
                flush_timer_armed: false,
                armed_timer_count: 0,
            })),
            shutdown_tx,
        }
    }

    /// Cancel any armed coalesced-Inbox flush timer and clear buffered items.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
        if let Ok(mut state) = self.inner.lock() {
            state.engine.clear_pending_inbox();
            state.flush_timer_armed = false;
        }
    }

    /// Number of Inbox items currently buffered waiting for the cooldown flush timer.
    #[must_use]
    pub fn pending_inbox_count(&self) -> usize {
        self.inner
            .lock()
            .map(|s| s.engine.pending_inbox_count())
            .unwrap_or(0)
    }

    /// Whether a one-shot Inbox flush timer is currently armed.
    #[must_use]
    pub fn is_flush_timer_armed(&self) -> bool {
        self.inner
            .lock()
            .map(|s| s.flush_timer_armed)
            .unwrap_or(false)
    }

    /// Total number of one-shot Inbox flush timers armed over this manager's lifetime.
    #[must_use]
    pub fn armed_timer_count(&self) -> usize {
        self.inner.lock().map(|s| s.armed_timer_count).unwrap_or(0)
    }
    /// Load persisted preferences from `data_dir` on first call.
    pub fn init_if_needed(&self, data_dir: &Path) {
        let Ok(mut state) = self.inner.lock() else {
            return;
        };
        if state.initialized {
            return;
        }
        state.prefs = load_prefs(data_dir);
        state.initialized = true;
    }

    #[must_use]
    pub fn prefs(&self) -> NotificationPrefs {
        self.inner
            .lock()
            .map(|s| s.prefs.clone())
            .unwrap_or_default()
    }

    pub fn set_prefs(
        &self,
        data_dir: &Path,
        prefs: NotificationPrefs,
    ) -> Result<NotificationPrefs, String> {
        save_prefs(data_dir, &prefs)?;
        if let Ok(mut state) = self.inner.lock() {
            if !prefs.enabled || !prefs.inbox_items {
                state.engine.clear_pending_inbox();
            }
            state.prefs = prefs.clone();
            state.initialized = true;
        }
        Ok(prefs)
    }

    pub fn toggle_enabled(&self, data_dir: &Path) -> Result<NotificationPrefs, String> {
        let mut next = self.prefs();
        next.enabled = !next.enabled;
        self.set_prefs(data_dir, next)
    }

    pub fn on_ws_connected(&self) {
        if let Ok(mut state) = self.inner.lock() {
            state.engine.on_ws_connected(Instant::now());
        }
    }

    pub fn mark_user_stop(&self) {
        if let Ok(mut state) = self.inner.lock() {
            state.engine.mark_user_stop();
        }
    }

    /// Core push-event dispatch path shared by Tauri runtime and deterministic async tests.
    ///
    /// When an Inbox item is buffered during [`INBOX_COOLDOWN`], arms a deduplicated one-shot
    /// flush timer so coalesced notifications are automatically delivered once the cooldown expires.
    pub fn handle_push_event_with<F, D, S>(
        &self,
        event: &PushEventPayload,
        window_focused: bool,
        is_window_focused: F,
        deliver: D,
        spawn_task: S,
    ) where
        F: Fn() -> bool + Send + 'static,
        D: Fn(NotificationPayload) + Send + Sync + 'static,
        S: FnOnce(std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'static>>),
    {
        let (maybe_notif, arm_delay) = {
            let Ok(mut state) = self.inner.lock() else {
                return;
            };
            let prefs = state.prefs.clone();
            let now = Instant::now();
            let immediate = state
                .engine
                .on_push_event(event, &prefs, window_focused, now);
            let arm_delay = if state.engine.pending_inbox_count() > 0
                && !state.flush_timer_armed
                && !*self.shutdown_tx.borrow()
            {
                state.flush_timer_armed = true;
                state.armed_timer_count = state.armed_timer_count.saturating_add(1);
                Some(
                    state
                        .engine
                        .remaining_inbox_cooldown(now)
                        .unwrap_or(Duration::ZERO),
                )
            } else {
                None
            };
            (immediate, arm_delay)
        };
        if let Some(notif) = maybe_notif {
            deliver(notif);
        }
        if let Some(delay) = arm_delay {
            let inner = Arc::clone(&self.inner);
            let shutdown_rx = self.shutdown_tx.subscribe();
            spawn_task(Box::pin(run_inbox_flush_timer(
                inner,
                shutdown_rx,
                delay,
                is_window_focused,
                deliver,
            )));
        }
    }

    pub fn handle_push_event<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        event: &PushEventPayload,
        window_focused: bool,
    ) {
        let app_for_focus = app.clone();
        let app_for_send = app.clone();
        self.handle_push_event_with(
            event,
            window_focused,
            move || is_main_window_focused(&app_for_focus),
            move |notif| send_os_notification(&app_for_send, &notif.title, &notif.body),
            |fut| {
                tauri::async_runtime::spawn(fut);
            },
        );
    }

    pub fn handle_daemon_status<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        status: Option<&DaemonStatus>,
        window_focused: bool,
    ) {
        let maybe_notif = {
            let Ok(mut state) = self.inner.lock() else {
                return;
            };
            let prefs = state.prefs.clone();
            state
                .engine
                .on_daemon_status(status, &prefs, window_focused, Instant::now())
        };
        if let Some(notif) = maybe_notif {
            send_os_notification(app, &notif.title, &notif.body);
        }
    }

    /// Dispatch a notification requested by JS polling fallback if master + runner_failures allow it
    /// and the main window is not focused.
    pub fn notify_runner_fallback<R: Runtime>(&self, app: &AppHandle<R>, title: &str, body: &str) {
        let allowed = self
            .inner
            .lock()
            .is_ok_and(|s| s.prefs.enabled && s.prefs.runner_failures);
        if !allowed || is_main_window_focused(app) {
            return;
        }
        send_os_notification(app, title, body);
    }
}

struct TimerArmedGuard {
    inner: Arc<Mutex<ManagerState>>,
    armed: bool,
}

impl TimerArmedGuard {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TimerArmedGuard {
    fn drop(&mut self) {
        if self.armed
            && let Ok(mut state) = self.inner.lock()
        {
            state.flush_timer_armed = false;
        }
    }
}

async fn run_inbox_flush_timer<F, D>(
    inner: Arc<Mutex<ManagerState>>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
    mut delay: Duration,
    is_window_focused: F,
    deliver: D,
) where
    F: Fn() -> bool + Send + 'static,
    D: Fn(NotificationPayload) + Send + 'static,
{
    let mut armed_guard = TimerArmedGuard {
        inner: Arc::clone(&inner),
        armed: true,
    };

    loop {
        if *shutdown_rx.borrow() {
            return;
        }
        if !delay.is_zero() {
            tokio::select! {
                biased;
                res = shutdown_rx.changed() => {
                    if res.is_err() || *shutdown_rx.borrow() {
                        return;
                    }
                }
                () = tokio::time::sleep(delay) => {}
            }
        }
        if *shutdown_rx.borrow() {
            return;
        }

        // Phase 1: verify items are still pending and cooldown has elapsed before checking focus.
        let ready_for_focus_check = {
            let Ok(mut state) = inner.lock() else {
                return;
            };
            if state.engine.pending_inbox_count() == 0 {
                state.flush_timer_armed = false;
                armed_guard.disarm();
                return;
            }
            if let Some(rem) = state.engine.remaining_inbox_cooldown(Instant::now())
                && !rem.is_zero()
            {
                delay = rem;
                false
            } else {
                true
            }
        };

        if !ready_for_focus_check {
            continue;
        }

        // Query window focus outside the state mutex to avoid any lock-ordering hazards.
        let focused = is_window_focused();
        if *shutdown_rx.borrow() {
            return;
        }

        // Phase 2: atomically flush and clear `flush_timer_armed` under the same lock so no
        // concurrent push event can observe `flush_timer_armed == true` after our final check.
        let maybe_notif = {
            let Ok(mut state) = inner.lock() else {
                return;
            };
            if state.engine.pending_inbox_count() == 0 {
                state.flush_timer_armed = false;
                armed_guard.disarm();
                return;
            }
            let now = Instant::now();
            if let Some(rem) = state.engine.remaining_inbox_cooldown(now)
                && !rem.is_zero()
            {
                delay = rem;
                continue;
            }
            let prefs = state.prefs.clone();
            let flushed = state.engine.flush_pending_inbox(&prefs, focused, now);
            if flushed.is_none() && (!prefs.enabled || !prefs.inbox_items) {
                state.engine.clear_pending_inbox();
            }
            state.flush_timer_armed = false;
            armed_guard.disarm();
            flushed
        };

        if let Some(notif) = maybe_notif {
            deliver(notif);
        }
        return;
    }
}

/// Returns `true` only when the main desktop window exists, is visible, and has focus.
#[must_use]
pub fn is_main_window_focused<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window("main")
        .map(|w| {
            let visible = w.is_visible().unwrap_or(false);
            let focused = w.is_focused().unwrap_or(false);
            visible && focused
        })
        .unwrap_or(false)
}

/// Send a native OS notification via `tauri-plugin-notification`.
pub fn send_os_notification<R: Runtime>(app: &AppHandle<R>, title: &str, body: &str) {
    if std::env::var_os("ESCUREL_DISABLE_OS_NOTIFICATIONS").is_some() {
        return;
    }
    let clean_title = sanitize_text(title, MAX_TITLE_CHARS);
    let clean_body = sanitize_text(body, MAX_BODY_CHARS);
    if clean_title.is_empty() && clean_body.is_empty() {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title(&clean_title)
        .body(&clean_body)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inbox_event(id: &str, title: &str) -> PushEventPayload {
        PushEventPayload {
            kind: "event".to_owned(),
            event_kind: Some("inbox".to_owned()),
            event_id: Some(id.to_owned()),
            label_skill: None,
            title: Some(title.to_owned()),
            status: None,
            run_id: None,
            root_event_id: None,
            instance_page_id: None,
            workspace: Some("personal".to_owned()),
            run_outcome: None,
            run_error_summary: None,
            sync_state: None,
        }
    }

    fn draft_event(id: &str, title: &str) -> PushEventPayload {
        PushEventPayload {
            kind: "event".to_owned(),
            event_kind: Some("system".to_owned()),
            event_id: Some(id.to_owned()),
            label_skill: Some("escurel:draft".to_owned()),
            title: Some(title.to_owned()),
            status: None,
            run_id: None,
            root_event_id: None,
            instance_page_id: None,
            workspace: Some("personal".to_owned()),
            run_outcome: None,
            run_error_summary: None,
            sync_state: None,
        }
    }

    fn run_finished_event(
        ev_id: &str,
        run_id: &str,
        outcome: &str,
        error: Option<&str>,
    ) -> PushEventPayload {
        PushEventPayload {
            kind: "event".to_owned(),
            event_kind: Some("system".to_owned()),
            event_id: Some(ev_id.to_owned()),
            label_skill: Some("escurel:run".to_owned()),
            title: Some("run-finished".to_owned()),
            status: Some("processed".to_owned()),
            run_id: Some(run_id.to_owned()),
            root_event_id: None,
            instance_page_id: None,
            workspace: Some("personal".to_owned()),
            run_outcome: Some(outcome.to_owned()),
            run_error_summary: error.map(str::to_owned),
            sync_state: None,
        }
    }

    fn sync_event(id: &str, sync_state: &str) -> PushEventPayload {
        PushEventPayload {
            kind: "event".to_owned(),
            event_kind: Some("system".to_owned()),
            event_id: Some(id.to_owned()),
            label_skill: Some("escurel:sync".to_owned()),
            title: Some(format!("Sync {sync_state}")),
            status: Some(sync_state.to_owned()),
            run_id: None,
            root_event_id: None,
            instance_page_id: None,
            workspace: Some("personal".to_owned()),
            run_outcome: None,
            run_error_summary: None,
            sync_state: Some(sync_state.to_owned()),
        }
    }

    fn daemon_status(state: DaemonState) -> DaemonStatus {
        DaemonStatus {
            state,
            running: state == DaemonState::Running,
            stale_lock: state == DaemonState::Stale,
            listen_url: None,
            pid: None,
            active_workspace: None,
            retrieval_mode: None,
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            embedding_provider: None,
            version: None,
            config_path: None,
            data_dir: None,
            config_exists: true,
            initialized: true,
            workspaces: Vec::new(),
            runner: None,
        }
    }

    #[test]
    fn focused_window_suppresses_all_notifications_and_clears_pending_inbox() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();

        assert_eq!(
            engine.on_push_event(&inbox_event("e1", "Supplier invoice"), &prefs, true, t0),
            None
        );
        assert_eq!(
            engine.on_push_event(&draft_event("e2", "Acme brief"), &prefs, true, t0),
            None
        );
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("e3", "r1", "failed", Some("boom")),
                &prefs,
                true,
                t0
            ),
            None
        );
        assert_eq!(
            engine.on_push_event(&sync_event("e4", "conflict"), &prefs, true, t0),
            None
        );
        assert_eq!(
            engine.on_daemon_status(Some(&daemon_status(DaemonState::Running)), &prefs, true, t0),
            None
        );
        assert_eq!(
            engine.on_daemon_status(Some(&daemon_status(DaemonState::Stale)), &prefs, true, t0),
            None
        );

        // Build up pending burst while unfocused, then focus window -> cleared.
        assert!(
            engine
                .on_push_event(&inbox_event("e5", "First"), &prefs, false, t0)
                .is_some()
        );
        assert_eq!(
            engine.on_push_event(
                &inbox_event("e6", "Second"),
                &prefs,
                false,
                t0 + Duration::from_secs(5)
            ),
            None
        );
        assert_eq!(engine.pending_inbox_count(), 1);
        assert_eq!(
            engine.flush_pending_inbox(&prefs, true, t0 + Duration::from_secs(35)),
            None
        );
        assert_eq!(engine.pending_inbox_count(), 0);
    }

    #[test]
    fn master_and_category_toggles_gate_notifications() {
        let mut engine = NotificationEngine::new();
        let t0 = Instant::now();

        let master_off = NotificationPrefs {
            enabled: false,
            ..NotificationPrefs::default()
        };
        assert_eq!(
            engine.on_push_event(&inbox_event("e1", "Hi"), &master_off, false, t0),
            None
        );
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("e2", "r1", "failed", Some("err")),
                &master_off,
                false,
                t0
            ),
            None
        );

        let no_inbox = NotificationPrefs {
            inbox_items: false,
            ..NotificationPrefs::default()
        };
        assert_eq!(
            engine.on_push_event(&inbox_event("e3", "Hi"), &no_inbox, false, t0),
            None
        );
        assert_eq!(
            engine.on_push_event(&draft_event("e4", "Draft"), &no_inbox, false, t0),
            None
        );
        assert!(
            engine
                .on_push_event(
                    &run_finished_event("e5", "r2", "failed", Some("timeout")),
                    &no_inbox,
                    false,
                    t0
                )
                .is_some()
        );

        let no_runner = NotificationPrefs {
            runner_failures: false,
            ..NotificationPrefs::default()
        };
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("e6", "r3", "dead_letter", Some("crash")),
                &no_runner,
                false,
                t0 + Duration::from_secs(20)
            ),
            None
        );

        let no_sync = NotificationPrefs {
            sync_and_daemon: false,
            ..NotificationPrefs::default()
        };
        assert_eq!(
            engine.on_push_event(&sync_event("e7", "auth_required"), &no_sync, false, t0),
            None
        );
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Running)),
                &no_sync,
                false,
                t0
            ),
            None
        );
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Stale)),
                &no_sync,
                false,
                t0
            ),
            None
        );
    }

    #[test]
    fn startup_grace_window_suppresses_initial_burst() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();
        engine.on_ws_connected(t0);

        assert_eq!(
            engine.on_push_event(
                &inbox_event("g1", "Replay"),
                &prefs,
                false,
                t0 + Duration::from_secs(1)
            ),
            None
        );
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("g2", "rg1", "failed", Some("old")),
                &prefs,
                false,
                t0 + Duration::from_millis(2999)
            ),
            None
        );

        let after = engine.on_push_event(
            &inbox_event("g3", "Fresh item"),
            &prefs,
            false,
            t0 + STARTUP_GRACE,
        );
        assert_eq!(
            after,
            Some(NotificationPayload {
                category: NotificationCategory::Inbox,
                title: "New in Escurel Inbox".to_owned(),
                body: "Fresh item".to_owned(),
            })
        );
    }

    #[test]
    fn dedup_cache_is_bounded_at_512_and_blocks_duplicates() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();

        let first = engine.on_push_event(&inbox_event("dup-1", "One"), &prefs, false, t0);
        assert!(first.is_some());
        // Even after cooldown, same event_id never notifies twice.
        let dup = engine.on_push_event(
            &inbox_event("dup-1", "One"),
            &prefs,
            false,
            t0 + Duration::from_secs(60),
        );
        assert_eq!(dup, None);

        // Same run_id never notifies twice even with a different event_id.
        assert!(
            engine
                .on_push_event(
                    &run_finished_event("rf-a", "run-42", "failed", Some("err")),
                    &prefs,
                    false,
                    t0
                )
                .is_some()
        );
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("rf-b", "run-42", "failed", Some("err")),
                &prefs,
                false,
                t0 + Duration::from_secs(60)
            ),
            None
        );

        // Bound check at DEDUP_CAPACITY (512).
        let mut bounded = NotificationEngine::new();
        for i in 0..DEDUP_CAPACITY {
            assert!(bounded.record_dedup(format!("k-{i}")));
        }
        assert!(!bounded.record_dedup("k-0".to_owned()));
        assert!(bounded.record_dedup(format!("k-{DEDUP_CAPACITY}")));
        assert!(!bounded.record_dedup("k-1".to_owned()));
        assert!(
            bounded.record_dedup("k-0".to_owned()),
            "oldest entry should be evicted"
        );
        assert!(!bounded.record_dedup("k-2".to_owned()));
    }

    #[test]
    fn inbox_burst_coalesces_with_30s_cooldown_and_ignores_internal_noise() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();

        // Internal noise is ignored completely.
        for (id, skill, title) in [
            ("n1", "escurel:triage-helper", "match"),
            ("n2", "escurel:run", "run-progress"),
            ("n3", "escurel:run-control", "cancel"),
            ("n4", "escurel:sync", "Sync synced"),
        ] {
            let mut ev = inbox_event(id, title);
            ev.label_skill = Some(skill.to_owned());
            if skill == "escurel:sync" {
                ev.sync_state = Some("synced".to_owned());
            }
            assert_eq!(engine.on_push_event(&ev, &prefs, false, t0), None);
        }

        // First real inbox item fires immediately.
        assert_eq!(
            engine.on_push_event(&inbox_event("i1", "Invoice from Nordic"), &prefs, false, t0),
            Some(NotificationPayload {
                category: NotificationCategory::Inbox,
                title: "New in Escurel Inbox".to_owned(),
                body: "Invoice from Nordic".to_owned(),
            })
        );

        // Burst inside 30s cooldown is coalesced.
        assert_eq!(
            engine.on_push_event(
                &inbox_event("i2", "Note A"),
                &prefs,
                false,
                t0 + Duration::from_secs(5)
            ),
            None
        );
        assert_eq!(
            engine.on_push_event(
                &inbox_event("i3", "Note B"),
                &prefs,
                false,
                t0 + Duration::from_secs(10)
            ),
            None
        );
        // Duplicate inside burst must not double-count.
        assert_eq!(
            engine.on_push_event(
                &inbox_event("i3", "Note B"),
                &prefs,
                false,
                t0 + Duration::from_secs(11)
            ),
            None
        );
        assert_eq!(engine.pending_inbox_count(), 2);

        // After 30s cooldown, next event emits coalesced count (2 queued + 1 new = 3).
        assert_eq!(
            engine.on_push_event(
                &inbox_event("i4", "Note C"),
                &prefs,
                false,
                t0 + INBOX_COOLDOWN
            ),
            Some(NotificationPayload {
                category: NotificationCategory::Inbox,
                title: "New in Escurel Inbox".to_owned(),
                body: "3 new items in Inbox".to_owned(),
            })
        );
        assert_eq!(engine.pending_inbox_count(), 0);

        // Flush helper works when no follow-up event arrives.
        assert_eq!(
            engine.on_push_event(
                &inbox_event("i5", "Note D"),
                &prefs,
                false,
                t0 + INBOX_COOLDOWN + Duration::from_secs(2)
            ),
            None
        );
        assert_eq!(
            engine.flush_pending_inbox(&prefs, false, t0 + INBOX_COOLDOWN * 2),
            Some(NotificationPayload {
                category: NotificationCategory::Inbox,
                title: "New in Escurel Inbox".to_owned(),
                body: "Note D".to_owned(),
            })
        );
    }

    #[test]
    fn approval_draft_event_uses_15s_cooldown() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();

        let first = engine.on_push_event(&draft_event("d1", "Renewal Brief"), &prefs, false, t0);
        assert_eq!(
            first,
            Some(NotificationPayload {
                category: NotificationCategory::Approval,
                title: "Approval needed".to_owned(),
                body: "Draft ready to review: Renewal Brief".to_owned(),
            })
        );

        assert_eq!(
            engine.on_push_event(
                &draft_event("d2", "Second Draft"),
                &prefs,
                false,
                t0 + Duration::from_secs(10)
            ),
            None
        );

        let mut review_draft = draft_event("d3", "draft-created");
        review_draft.label_skill = Some("escurel:review".to_owned());
        assert_eq!(
            engine.on_push_event(&review_draft, &prefs, false, t0 + APPROVAL_COOLDOWN),
            Some(NotificationPayload {
                category: NotificationCategory::Approval,
                title: "Approval needed".to_owned(),
                body: "Draft ready to review: draft-created".to_owned(),
            })
        );
    }

    #[test]
    fn runner_failure_bypasses_inbox_cooldown_and_handles_dead_letter() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();

        // Trigger Inbox cooldown first.
        assert!(
            engine
                .on_push_event(&inbox_event("i1", "Hello"), &prefs, false, t0)
                .is_some()
        );

        // Failed run 1 second later must NOT be hidden by Inbox cooldown.
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("rf1", "run-1", "failed", Some("auth expired")),
                &prefs,
                false,
                t0 + Duration::from_secs(1)
            ),
            Some(NotificationPayload {
                category: NotificationCategory::RunnerFailure,
                title: "Runner run failed".to_owned(),
                body: "auth expired".to_owned(),
            })
        );

        // Successful/cancelled runs never notify.
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("rf2", "run-2", "ok", None),
                &prefs,
                false,
                t0 + Duration::from_secs(20)
            ),
            None
        );
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("rf3", "run-3", "cancelled", None),
                &prefs,
                false,
                t0 + Duration::from_secs(21)
            ),
            None
        );

        // dead_letter notifies with fallback body when summary is empty.
        assert_eq!(
            engine.on_push_event(
                &run_finished_event("rf4", "run-4", "dead_letter", None),
                &prefs,
                false,
                t0 + Duration::from_secs(22)
            ),
            Some(NotificationPayload {
                category: NotificationCategory::RunnerFailure,
                title: "Runner run failed".to_owned(),
                body: "A background run failed. Open Escurel for details.".to_owned(),
            })
        );
    }

    #[test]
    fn sync_attention_is_edge_triggered_and_resets_on_synced() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();

        assert_eq!(
            engine.on_push_event(&sync_event("s1", "synced"), &prefs, false, t0),
            None
        );
        assert_eq!(
            engine.on_push_event(&sync_event("s2", "conflict"), &prefs, false, t0),
            Some(NotificationPayload {
                category: NotificationCategory::SyncAttention,
                title: "Sync needs attention".to_owned(),
                body: "Sync conflict detected — open Escurel to resolve".to_owned(),
            })
        );
        // Repeated conflict/error while already alerting stays quiet.
        assert_eq!(
            engine.on_push_event(&sync_event("s3", "conflict"), &prefs, false, t0),
            None
        );
        assert_eq!(
            engine.on_push_event(&sync_event("s4", "error"), &prefs, false, t0),
            None
        );
        // Recovery resets edge.
        assert_eq!(
            engine.on_push_event(&sync_event("s5", "synced"), &prefs, false, t0),
            None
        );
        // Next transition fires again.
        assert_eq!(
            engine.on_push_event(&sync_event("s6", "auth_required"), &prefs, false, t0),
            Some(NotificationPayload {
                category: NotificationCategory::SyncAttention,
                title: "Sync needs attention".to_owned(),
                body: "Sync sign-in required — reconnect your account".to_owned(),
            })
        );
    }

    #[test]
    fn daemon_attention_is_edge_triggered_resets_on_running_and_respects_user_stop() {
        let mut engine = NotificationEngine::new();
        let prefs = NotificationPrefs::default();
        let t0 = Instant::now();

        // Stopped before ever running does not notify.
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Stopped)),
                &prefs,
                false,
                t0
            ),
            None
        );
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Running)),
                &prefs,
                false,
                t0
            ),
            None
        );
        // Unexpected Running -> Stale notifies once.
        assert_eq!(
            engine
                .on_daemon_status(Some(&daemon_status(DaemonState::Stale)), &prefs, false, t0)
                .map(|n| n.category),
            Some(NotificationCategory::DaemonAttention)
        );
        assert_eq!(
            engine.on_daemon_status(Some(&daemon_status(DaemonState::Stale)), &prefs, false, t0),
            None
        );
        // Recover to Running, then user explicitly clicks Stop.
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Running)),
                &prefs,
                false,
                t0
            ),
            None
        );
        engine.mark_user_stop();
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Stopped)),
                &prefs,
                false,
                t0
            ),
            None
        );
        // Start again -> user_stopped_daemon resets -> unexpected stop alerts.
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Running)),
                &prefs,
                false,
                t0
            ),
            None
        );
        assert_eq!(
            engine
                .on_daemon_status(
                    Some(&daemon_status(DaemonState::Stopped)),
                    &prefs,
                    false,
                    t0
                )
                .map(|n| n.title),
            Some("Escurel daemon stopped".to_owned())
        );
        assert_eq!(
            engine.on_daemon_status(
                Some(&daemon_status(DaemonState::Stopped)),
                &prefs,
                false,
                t0
            ),
            None
        );
    }

    #[test]
    fn sanitize_text_strips_controls_json_and_bearer_tokens_and_truncates() {
        assert_eq!(
            sanitize_text("  Hello\r\n\tworld\u{0007}  ", 64),
            "Hello world"
        );
        assert_eq!(sanitize_text(r#"{"token":"secret","ok":false}"#, 140), "");
        assert_eq!(sanitize_text("[1,2,3]", 140), "");
        assert_eq!(
            sanitize_text("Auth failed: Bearer eyJhbGciOiJIUzI1NiJ9.xyz", 140),
            "Auth failed: Bearer [REDACTED]"
        );
        assert_eq!(sanitize_text(&"a".repeat(200), 140).chars().count(), 140);
        assert_eq!(sanitize_text(&"b".repeat(100), 64).chars().count(), 64);
    }

    #[test]
    fn prefs_round_trip_atomically_with_0600_mode_and_defaults() {
        let tmp = tempfile::tempdir().expect("tempdir");
        // Missing file -> defaults (all enabled).
        assert_eq!(load_prefs(tmp.path()), NotificationPrefs::default());

        let custom = NotificationPrefs {
            enabled: false,
            inbox_items: true,
            runner_failures: false,
            sync_and_daemon: true,
        };
        save_prefs(tmp.path(), &custom).expect("save prefs");
        assert_eq!(load_prefs(tmp.path()), custom);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(prefs_path(tmp.path()))
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Partial JSON fills missing fields with true.
        std::fs::write(prefs_path(tmp.path()), r#"{"inbox_items":false}"#).expect("write");
        assert_eq!(
            load_prefs(tmp.path()),
            NotificationPrefs {
                enabled: true,
                inbox_items: false,
                runner_failures: true,
                sync_and_daemon: true,
            }
        );

        // Corrupt JSON falls back safely to defaults.
        std::fs::write(prefs_path(tmp.path()), "{not json").expect("write");
        assert_eq!(load_prefs(tmp.path()), NotificationPrefs::default());
    }

    #[tokio::test]
    async fn p2_4_async_inbox_burst_flushes_coalesced_summary_after_cooldown() {
        let cooldown = Duration::from_millis(70);
        let mgr = NotificationManager::with_inbox_cooldown(cooldown);
        let delivered: Arc<Mutex<Vec<NotificationPayload>>> = Arc::new(Mutex::new(Vec::new()));
        let wake = Arc::new(tokio::sync::Notify::new());

        let dispatch = |ev: PushEventPayload, focused: bool| {
            let d = Arc::clone(&delivered);
            let w = Arc::clone(&wake);
            mgr.handle_push_event_with(
                &ev,
                focused,
                || false,
                move |payload| {
                    d.lock().unwrap().push(payload);
                    w.notify_one();
                },
                |fut| {
                    tokio::spawn(fut);
                },
            );
        };

        // (a) First item fires immediately without arming a flush timer.
        dispatch(inbox_event("b1", "First invoice"), false);
        assert_eq!(delivered.lock().unwrap().len(), 1);
        assert_eq!(delivered.lock().unwrap()[0].body, "First invoice");
        assert_eq!(mgr.armed_timer_count(), 0);
        assert!(!mgr.is_flush_timer_armed());

        // (b) 3 items arriving inside cooldown buffer and arm at most ONE flush timer.
        dispatch(inbox_event("b2", "Note A"), false);
        dispatch(inbox_event("b3", "Note B"), false);
        dispatch(inbox_event("b4", "Note C"), false);
        assert_eq!(delivered.lock().unwrap().len(), 1);
        assert_eq!(mgr.pending_inbox_count(), 3);
        assert_eq!(mgr.armed_timer_count(), 1);
        assert!(mgr.is_flush_timer_armed());

        // Wait for automatic coalesced flush once cooldown expires.
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if delivered.lock().unwrap().len() >= 2 {
                    break;
                }
                wake.notified().await;
            }
        })
        .await
        .expect("coalesced inbox burst must flush automatically after cooldown");

        {
            let got = delivered.lock().unwrap();
            assert_eq!(got.len(), 2);
            assert_eq!(
                got[1],
                NotificationPayload {
                    category: NotificationCategory::Inbox,
                    title: "New in Escurel Inbox".to_owned(),
                    body: "3 new items in Inbox".to_owned(),
                }
            );
        }
        assert_eq!(mgr.pending_inbox_count(), 0);
        assert!(!mgr.is_flush_timer_armed());

        // Verify no double-flush occurs if we wait another cooldown interval.
        tokio::time::sleep(cooldown + Duration::from_millis(40)).await;
        assert_eq!(delivered.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn p2_4_async_no_double_flush_when_queue_already_drained_and_clean_shutdown() {
        use std::sync::atomic::{AtomicBool, Ordering};

        // Part 1: Queue already drained (window became focused) -> timer exits cleanly, no flush.
        let cooldown = Duration::from_millis(70);
        let mgr = NotificationManager::with_inbox_cooldown(cooldown);
        let delivered: Arc<Mutex<Vec<NotificationPayload>>> = Arc::new(Mutex::new(Vec::new()));
        let focused_flag = Arc::new(AtomicBool::new(false));

        let send = |m: &NotificationManager,
                    ev: PushEventPayload,
                    d: &Arc<Mutex<Vec<NotificationPayload>>>,
                    f: &Arc<AtomicBool>| {
            let d_clone = Arc::clone(d);
            let f_clone = Arc::clone(f);
            m.handle_push_event_with(
                &ev,
                f.load(Ordering::SeqCst),
                move || f_clone.load(Ordering::SeqCst),
                move |payload| {
                    d_clone.lock().unwrap().push(payload);
                },
                |fut| {
                    tokio::spawn(fut);
                },
            );
        };

        send(
            &mgr,
            inbox_event("d1", "Initial"),
            &delivered,
            &focused_flag,
        );
        assert_eq!(delivered.lock().unwrap().len(), 1);
        send(
            &mgr,
            inbox_event("d2", "Buffered"),
            &delivered,
            &focused_flag,
        );
        assert_eq!(mgr.pending_inbox_count(), 1);
        assert!(mgr.is_flush_timer_armed());

        // User focuses the window before cooldown expires -> pending burst is suppressed.
        focused_flag.store(true, Ordering::SeqCst);
        tokio::time::sleep(cooldown + Duration::from_millis(60)).await;
        assert_eq!(delivered.lock().unwrap().len(), 1);
        assert_eq!(mgr.pending_inbox_count(), 0);
        assert!(!mgr.is_flush_timer_armed());

        // Part 2: Clean shutdown cancels pending timer without delivering.
        let mgr2 = NotificationManager::with_inbox_cooldown(Duration::from_millis(80));
        let delivered2: Arc<Mutex<Vec<NotificationPayload>>> = Arc::new(Mutex::new(Vec::new()));
        let unfocused = Arc::new(AtomicBool::new(false));

        send(&mgr2, inbox_event("s1", "First"), &delivered2, &unfocused);
        send(&mgr2, inbox_event("s2", "Second"), &delivered2, &unfocused);
        send(&mgr2, inbox_event("s3", "Third"), &delivered2, &unfocused);
        assert_eq!(delivered2.lock().unwrap().len(), 1);
        assert!(mgr2.is_flush_timer_armed());

        mgr2.shutdown();
        tokio::time::sleep(Duration::from_millis(140)).await;
        assert_eq!(
            delivered2.lock().unwrap().len(),
            1,
            "shutdown must cancel armed timer with zero post-shutdown notifications"
        );
        assert_eq!(mgr2.pending_inbox_count(), 0);
        assert!(!mgr2.is_flush_timer_armed());

        // Part 3: Dropping manager cancels armed timer cleanly too.
        let delivered3: Arc<Mutex<Vec<NotificationPayload>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let mgr3 = NotificationManager::with_inbox_cooldown(Duration::from_millis(80));
            send(&mgr3, inbox_event("x1", "One"), &delivered3, &unfocused);
            send(&mgr3, inbox_event("x2", "Two"), &delivered3, &unfocused);
            assert_eq!(delivered3.lock().unwrap().len(), 1);
            assert!(mgr3.is_flush_timer_armed());
        }
        tokio::time::sleep(Duration::from_millis(140)).await;
        assert_eq!(
            delivered3.lock().unwrap().len(),
            1,
            "dropping NotificationManager must cancel armed timer cleanly"
        );
    }

    #[tokio::test]
    async fn p2_4_async_single_buffered_item_and_back_to_back_bursts_and_already_drained_by_event()
    {
        // 1. Single buffered item flushes with its own title, then a second burst arms a 2nd timer.
        let cooldown = Duration::from_millis(60);
        let mgr = NotificationManager::with_inbox_cooldown(cooldown);
        let delivered: Arc<Mutex<Vec<NotificationPayload>>> = Arc::new(Mutex::new(Vec::new()));
        let wake = Arc::new(tokio::sync::Notify::new());

        let send = |ev: PushEventPayload, focused: bool| {
            let d = Arc::clone(&delivered);
            let w = Arc::clone(&wake);
            mgr.handle_push_event_with(
                &ev,
                focused,
                || false,
                move |payload| {
                    d.lock().unwrap().push(payload);
                    w.notify_one();
                },
                |fut| {
                    tokio::spawn(fut);
                },
            );
        };

        send(inbox_event("m1", "First"), false);
        send(inbox_event("m2", "Solo buffered item"), false);
        assert_eq!(mgr.armed_timer_count(), 1);

        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if delivered.lock().unwrap().len() >= 2 {
                    break;
                }
                wake.notified().await;
            }
        })
        .await
        .expect("solo buffered item must flush");
        assert_eq!(delivered.lock().unwrap()[1].body, "Solo buffered item");

        // Second burst right after flush enters cooldown and arms a fresh timer (#2).
        send(inbox_event("m3", "Burst2 A"), false);
        send(inbox_event("m4", "Burst2 B"), false);
        assert_eq!(mgr.armed_timer_count(), 2);

        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if delivered.lock().unwrap().len() >= 3 {
                    break;
                }
                wake.notified().await;
            }
        })
        .await
        .expect("second burst must flush automatically");
        assert_eq!(delivered.lock().unwrap()[2].body, "2 new items in Inbox");

        // 2. Queue drained explicitly by a focused push event before timer fires -> zero double-flush.
        send(inbox_event("m5", "Will be cleared"), false);
        assert!(mgr.is_flush_timer_armed());
        send(inbox_event("m6", "User opened app"), true);
        assert_eq!(mgr.pending_inbox_count(), 0);
        tokio::time::sleep(cooldown + Duration::from_millis(50)).await;
        assert_eq!(
            delivered.lock().unwrap().len(),
            3,
            "already-drained queue must never double-flush"
        );
        assert!(!mgr.is_flush_timer_armed());
    }
}
