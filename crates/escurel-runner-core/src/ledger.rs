//! The runner-local **run ledger** + the idempotency half of the
//! loop-control gate (#149), extended with the depth/budget/cycle
//! dead-lettering controls (#157).
//!
//! ## Terminal-vs-retriable matrix (#149 / #155 / #157)
//!
//! The ledger distinguishes two flavours of "finished":
//!
//! | status        | idempotency-terminal? | meaning                                  |
//! |---------------|-----------------------|------------------------------------------|
//! | `pending`     | no (in-flight)        | created, not yet reconciled              |
//! | `processed`   | **yes**               | confirmed success — never re-run         |
//! | `dead_letter` | **yes**               | depth/cycle/budget block — never re-run  |
//! | `failed`      | **no (retriable)**    | not yet run to a verdict (an enqueue     |
//! |               |                       | that could not be admitted, a restart    |
//! |               |                       | orphan) — the poller backstop MAY        |
//! |               |                       | re-attempt it                            |
//!
//! A run that reached a verdict never ends `failed`: a permanent failure
//! (`permanent`), an exhausted retry budget (`retries_exhausted`) and
//! unparseable output (`bad_output`) all dead-letter, so one refused event
//! costs one run, not the per-root budget (live smoke of P3, 2026-09-23).
//!
//! The #149 gate originally treated `failed` as terminal-for-idempotency,
//! which permanently wedged an event that merely failed *transiently*. #155
//! gave failures a retry policy; #157 finishes the job: only `processed` and
//! `dead_letter` are genuinely terminal, so a `failed` row no longer blocks a
//! re-delivery (the poller re-pulls the still-`inbox` event, and `begin_run`
//! re-claims the failed row rather than reporting `AlreadyTerminal`). A
//! `dead_letter` IS terminal — a depth/cycle/budget block is a deliberate,
//! permanent decision the operator must DLQ-requeue to override.
//!
//! [`docs/contract/agent-orchestration.md`](https://github.com/DataZooDE/escurel/blob/main/docs/contract/agent-orchestration.md)
//! §Architecture item 4 calls for a *runner-local durable store — its own
//! SQLite/DuckDB file, **not** the tenant store* — with one row per run,
//! the basis of every later loop control. §Lifecycle step 4 (the
//! loop-control gate) opens with idempotency: "drop if `event_id` already
//! terminal (idempotency); drop if in-flight … else create `run_id`, write
//! `pending`."
//!
//! This module is the **durable authority** for that idempotency. It is a
//! thin embedded DuckDB file (owner decision 2026-09-22: DuckDB is the only
//! embedded store in escurel; the runner epic's SQLite was a deviation, and
//! a SQLite-era file is imported once on open). A unique constraint on
//! `(tenant, event_id)` makes "exactly one run per event" a database
//! invariant rather than an application convention, so two racing triggers
//! for the same event yield exactly one [`LedgerDecision::Created`].
//!
//! The full depth/budget/cycle controls (#157) and cascade lineage (#156)
//! are out of scope here; the schema carries `depth` + `root_event_id`
//! columns now (minimal hooks) so those work-items extend the ledger
//! rather than migrate it.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use duckdb::Connection;

use crate::Trigger;

/// Terminal/in-flight status of a run row. See the module docs for the full
/// terminal-vs-retriable matrix.
///
/// Only `processed` and `dead_letter` are **idempotency-terminal** (a
/// re-delivery of their `(tenant, event_id)` is dropped). `pending` is
/// in-flight; `failed` is *retriable* — a transient exhaustion that an
/// operator re-drive or the poller backstop may re-attempt, so it does NOT
/// wedge the event at the idempotency gate (#157 reconciles the #149
/// failed-terminal rough edge).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    /// Run created, not yet reconciled. The in-flight state.
    Pending,
    /// Run completed successfully (the agent's write was confirmed).
    Processed,
    /// Run failed transiently (exhausted retries). **Retriable** — not
    /// idempotency-terminal, so a re-drive can re-attempt it.
    Failed,
    /// Run dead-lettered by a loop control (depth/cycle/budget) — a
    /// deliberate, permanent block. Idempotency-terminal; only a DLQ
    /// requeue overrides it. Carries a `reason` (see [`DeadLetterReason`]).
    DeadLetter,
    /// Run cancelled while live (workbench backend P2-3a): the harness was
    /// stopped and nothing landed. Idempotency-terminal — the poller never
    /// re-runs a cancelled event; an explicit `retry` control re-drives it.
    Cancelled,
    /// A plan-mode run (workbench backend P2-5b): the harness reported its
    /// plan and stopped; nothing landed. Terminal — the event stays in the
    /// inbox and is not re-run; an approval is a new manual start.
    Planned,
}

/// The reason a run was dead-lettered by a loop control (#157). Recorded in
/// the ledger's `reason` column and read back via `/debug/run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadLetterReason {
    /// `trigger.lineage.depth` exceeded `ESCUREL_RUNNER_MAX_DEPTH`.
    DepthExceeded,
    /// The candidate instance is already in the lineage's instance chain —
    /// admitting the run would close a cascade cycle.
    Cycle,
    /// The per-root run budget (`ESCUREL_RUNNER_MAX_RUNS_PER_ROOT`) is spent.
    BudgetExceeded,
    /// The reconciler exhausted its retry-attempts cap on a transient failure
    /// (#158). A terminal dead-letter — the operator must DLQ-requeue to
    /// re-attempt — rather than a bare retriable `failed`.
    RetriesExhausted,
    /// The harness produced output the adapter could not parse (#158). A
    /// re-run won't fix a broken harness contract, so it dead-letters.
    BadOutput,
    /// The workflow reducer pass on this run's terminal transition failed
    /// (async-ops Phase 0.3, Bug B). The run's own effect already landed, but
    /// the parent plan could not be advanced, so the run is dead-lettered
    /// (rather than left `processed`) to surface the stall to the DLQ.
    ReducerFailed,
    /// A permanent failure (a non-zero harness exit, a 4xx, a refused write,
    /// a harness outside the allow-list): re-running the same request would
    /// not change the answer. Dead-lettered (owner decision after the live
    /// smoke of P3, 2026-09-23) rather than left as a retriable `failed` row,
    /// which the poller re-claimed as a NEW run every interval until the
    /// per-root budget was spent. A human `requeue` / `retry` re-drives it.
    Permanent,
}

impl DeadLetterReason {
    /// The wire/DB string for this reason.
    pub fn as_str(self) -> &'static str {
        match self {
            DeadLetterReason::DepthExceeded => "depth_exceeded",
            DeadLetterReason::Cycle => "cycle",
            DeadLetterReason::BudgetExceeded => "budget_exceeded",
            DeadLetterReason::RetriesExhausted => "retries_exhausted",
            DeadLetterReason::BadOutput => "bad_output",
            DeadLetterReason::ReducerFailed => "reducer_failed",
            DeadLetterReason::Permanent => "permanent",
        }
    }
}

impl std::fmt::Display for DeadLetterReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl RunStatus {
    /// The wire/DB string for this status.
    pub fn as_str(self) -> &'static str {
        match self {
            RunStatus::Pending => "pending",
            RunStatus::Processed => "processed",
            RunStatus::Failed => "failed",
            RunStatus::DeadLetter => "dead_letter",
            RunStatus::Cancelled => "cancelled",
            RunStatus::Planned => "planned",
        }
    }

    /// Parse a DB string back into a [`RunStatus`]. The legacy `dead` value
    /// (pre-#157) maps to [`RunStatus::DeadLetter`] for forward-compat.
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(RunStatus::Pending),
            "processed" => Some(RunStatus::Processed),
            "failed" => Some(RunStatus::Failed),
            "dead_letter" | "dead" => Some(RunStatus::DeadLetter),
            "cancelled" => Some(RunStatus::Cancelled),
            "planned" => Some(RunStatus::Planned),
            _ => None,
        }
    }

    /// Whether this status is **idempotency-terminal** — a row in this state
    /// makes its `(tenant, event_id)` idempotent (a re-delivery is dropped).
    /// `failed` is deliberately NOT terminal here (it is retriable); see the
    /// module-level matrix.
    fn is_terminal(self) -> bool {
        matches!(
            self,
            RunStatus::Processed
                | RunStatus::DeadLetter
                | RunStatus::Cancelled
                | RunStatus::Planned
        )
    }
}

/// A newtype over a run's identifier (a ULID string).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunId(pub String);

impl RunId {
    /// Mint a fresh, monotonic-ish run id.
    fn new() -> Self {
        RunId(ulid::Ulid::new().to_string())
    }

    /// Borrow the underlying string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RunId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Outcome of [`Ledger::begin_run`] — the idempotency decision at the
/// dispatch gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerDecision {
    /// No prior run for `(tenant, event_id)`; a fresh `pending` row was
    /// inserted. The caller proceeds to enqueue. Carries the new run id.
    Created(RunId),
    /// A run for `(tenant, event_id)` already exists in a **terminal**
    /// state (`processed`/`failed`/`dead`). The trigger is a re-delivery of
    /// an already-handled event → drop (idempotency).
    AlreadyTerminal,
    /// A run for `(tenant, event_id)` exists and is still `pending`
    /// (in-flight). The trigger is a concurrent/overlapping delivery →
    /// drop (dedup).
    InFlight,
    /// A DIFFERENT event carrying the same content was already folded into
    /// the same instance. The trigger is the same material captured twice —
    /// a thread forwarded again, an upstream replaying with a fresh id — so
    /// running it would fold the same thing in twice and cost a model call to
    /// do it. Carries the run that already did the work.
    DuplicateContent(RunId),
}

/// Errors raised by the run ledger.
#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    #[error(
        "cannot retain private skill instructions: ledger directory {0} must be owner-only (mode 0700). Set ESCUREL_RUNNER_LEDGER_PATH inside a private runner directory; do not chmod a shared directory"
    )]
    UnprotectedDirectory(String),
    #[error("run {0} already has a different captured policy")]
    PolicyConflict(String),
    #[error("invalid captured run policy: {0}")]
    Policy(#[from] serde_json::Error),
    #[error("cannot protect runner ledger: {0}")]
    Permissions(#[from] std::io::Error),
    /// The underlying DuckDB store returned an error.
    #[error("run ledger duckdb error: {0}")]
    Store(#[from] duckdb::Error),
    /// A SQLite-era ledger file could not be imported (the runner refuses to
    /// start on an empty ledger: it would re-run every event it once ran).
    #[error("run ledger: legacy SQLite ledger at {path} could not be imported: {reason}")]
    LegacyImport { path: String, reason: String },
    /// A run id referenced by [`Ledger::mark`] was not found.
    #[error("run ledger: run {0} not found")]
    NotFound(String),
}

/// A snapshot of one run row, for introspection (`get_run`, the runner's
/// `/debug/ledger` surface).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecord {
    /// The run's id.
    pub run_id: String,
    /// Owning tenant.
    pub tenant: String,
    /// The triggering event id.
    pub event_id: String,
    /// The target instance page, if the event was already assigned.
    pub instance_page_id: Option<String>,
    /// Content hash for `(instance, content-hash)` dedup (#157); `None` for
    /// now.
    pub content_hash: Option<String>,
    /// The instance page the completed run produced, read back from `/mcp`
    /// by the reconciler (#155). `None` until the run completes (and for a
    /// run that produced no instance write). Distinct from
    /// [`Self::instance_page_id`], which is the *pre-flagged* target carried
    /// by the trigger — `produced_instance_page_id` is the *confirmed*
    /// instance the effect actually landed on.
    pub produced_instance_page_id: Option<String>,
    /// The confirmed version of [`Self::produced_instance_page_id`] after the
    /// run, read back via `expand` (#155). `None` until completion.
    pub produced_version: Option<String>,
    /// Current status.
    pub status: RunStatus,
    /// Cascade depth (`0` for a webhook-origin trigger).
    pub depth: u32,
    /// The event at the root of this cascade.
    pub root_event_id: String,
    /// The dead-letter reason (`depth_exceeded` / `cycle` /
    /// `budget_exceeded`), when [`Self::status`] is
    /// [`RunStatus::DeadLetter`]; `None` otherwise.
    pub reason: Option<String>,
}

/// Aggregate run counts grouped by [`RunStatus`], obtained in a single ledger query.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RunStatusCounts {
    pub pending: u64,
    pub processed: u64,
    pub failed: u64,
    pub dead_letter: u64,
    pub cancelled: u64,
    pub planned: u64,
    pub total: u64,
}

/// The runner-local durable run ledger.
///
/// Backed by a single SQLite file (its own — never the tenant store). The
/// connection is wrapped in a [`Mutex`] so the `Ledger` is `Send + Sync`
/// and safe to share (e.g. behind an `Arc`) across the webhook handler and
/// the poller; SQLite itself serialises writes, and the unique constraint
/// is the real concurrency guard.
#[derive(Debug)]
pub struct Ledger {
    #[cfg_attr(not(unix), allow(dead_code))]
    parent: Option<std::path::PathBuf>,
    conn: Mutex<Connection>,
    status_queries: AtomicU64,
}

impl Ledger {
    /// Open (creating + migrating if needed) the ledger at `path`.
    ///
    /// The schema is idempotent (`CREATE TABLE IF NOT EXISTS`), so
    /// re-opening an existing file is a no-op migration — that is what
    /// gives the ledger its survive-a-restart durability.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, LedgerError> {
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if !parent.exists() {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(parent)?;
        }
        // A ledger written by the SQLite-era runner (before 2026-09-22) at
        // this path — or at the old default next to a new default — is
        // imported ONCE: its rows are the idempotency history, and a runner
        // that started on an empty ledger would re-run everything it once
        // ran. The legacy file is kept aside as `<name>.sqlite.legacy`.
        let legacy = legacy_sqlite_at(path);
        let conn = Connection::open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Self::migrate(&conn)?;
        if let Some(legacy_path) = legacy {
            import_legacy_sqlite(&conn, &legacy_path)?;
        }
        Ok(Self {
            parent: Some(parent.to_owned()),
            conn: Mutex::new(conn),
            status_queries: AtomicU64::new(0),
        })
    }

    /// Open an in-memory ledger (tests for non-persistence cases only — the
    /// durable behaviour must be tested against a real file).
    #[cfg(test)]
    pub(crate) fn open_in_memory() -> Result<Self, LedgerError> {
        let conn = Connection::open_in_memory()?;
        Self::migrate(&conn)?;
        Ok(Self {
            parent: None,
            conn: Mutex::new(conn),
            status_queries: AtomicU64::new(0),
        })
    }

    fn migrate(conn: &Connection) -> Result<(), LedgerError> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS runs (
                 run_id           TEXT PRIMARY KEY,
                 tenant           TEXT NOT NULL,
                 event_id         TEXT NOT NULL,
                 instance_page_id TEXT,
                 content_hash     TEXT,
                 status           TEXT NOT NULL,
                 depth            INTEGER NOT NULL DEFAULT 0,
                 root_event_id    TEXT NOT NULL,
                 created_at       TEXT NOT NULL,
                 updated_at       TEXT NOT NULL
             );
             CREATE UNIQUE INDEX IF NOT EXISTS runs_tenant_event
                 ON runs (tenant, event_id);",
        )?;
        // #155 read-back columns: the confirmed instance + version the run
        // produced. Added with `ALTER TABLE … ADD COLUMN` (ignoring the
        // "duplicate column" error on re-open) so an existing ledger file
        // migrates in place rather than needing a rebuild.
        add_column_if_missing(conn, "produced_instance_page_id")?;
        add_column_if_missing(conn, "produced_version")?;
        // #157 dead-letter reason: `depth_exceeded` / `cycle` /
        // `budget_exceeded` for a run blocked by a loop control. Added in
        // place via `ALTER TABLE` so an existing ledger file migrates rather
        // than rebuilds.
        add_column_if_missing(conn, "reason")?;
        // The label tails' resume cursors (hardening H2): one row per label
        // the runner subscribes to (`escurel:review`, `escurel:run-control`),
        // so a restart resumes where it left off instead of skipping to the
        // end of the label.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS run_policies (
                 run_id TEXT PRIMARY KEY,
                 policy TEXT NOT NULL
             );
             ALTER TABLE run_policies ADD COLUMN IF NOT EXISTS improvement_request TEXT;
             ALTER TABLE run_policies ADD COLUMN IF NOT EXISTS proposal_attempts INTEGER DEFAULT 0;
             ALTER TABLE run_policies ADD COLUMN IF NOT EXISTS proposal TEXT;
             ALTER TABLE run_policies ADD COLUMN IF NOT EXISTS evaluation TEXT;
             CREATE TABLE IF NOT EXISTS run_predecessors (
                 run_id TEXT PRIMARY KEY,
                 predecessor_run_id TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS tail_cursors (
                 label      TEXT PRIMARY KEY,
                 cursor     TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS tail_marks (
                 label      TEXT PRIMARY KEY,
                 event_id   TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS ledger_meta (
                 key   TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );",
        )?;
        Ok(())
    }

    /// Write-once captured policy, durable before any harness is allowed to run.
    /// Retained with this ledger, including policies of replaced admission rows.
    pub fn capture_policy(
        &self,
        run_id: &str,
        policy: &crate::RunPolicy,
    ) -> Result<(), LedgerError> {
        #[cfg(unix)]
        if let Some(parent) = &self.parent {
            use std::os::unix::fs::PermissionsExt;
            if std::fs::metadata(parent)?.permissions().mode() & 0o077 != 0 {
                return Err(LedgerError::UnprotectedDirectory(
                    parent.display().to_string(),
                ));
            }
        }
        let conn = self.conn.lock().expect("run ledger mutex");
        let serialized = serde_json::to_string(policy)?;
        let mut stmt = conn.prepare("SELECT policy FROM run_policies WHERE run_id = $1")?;
        let mut rows = stmt.query(duckdb::params![run_id])?;
        if let Some(row) = rows.next()? {
            let existing: String = row.get(0)?;
            return if existing == serialized {
                Ok(())
            } else {
                Err(LedgerError::PolicyConflict(run_id.to_owned()))
            };
        }
        conn.execute(
            "INSERT INTO run_policies (run_id, policy) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            duckdb::params![run_id, serialized],
        )?;
        Ok(())
    }

    /// Reserve before calling a proposer. Charges survive crash and replacement runs
    /// because captured policies are immutable history in this same private ledger.
    pub fn reserve_proposal(
        &self,
        run_id: &str,
        request: &str,
        maximum: u32,
    ) -> Result<bool, LedgerError> {
        if !(1..=3).contains(&maximum) {
            return Ok(false);
        }
        let mut conn = self.conn.lock().expect("run ledger mutex");
        let tx = conn.transaction()?;
        let spent: i64 = tx.query_row("SELECT COALESCE(SUM(proposal_attempts), 0)::BIGINT FROM run_policies WHERE improvement_request = $1", [request], |row| row.get(0))?;
        if spent >= i64::from(maximum) {
            return Ok(false);
        }
        let changed = tx.execute("UPDATE run_policies SET improvement_request = $1, proposal_attempts = proposal_attempts + 1 WHERE run_id = $2 AND (improvement_request IS NULL OR improvement_request = $1)", duckdb::params![request, run_id])?;
        tx.commit()?;
        Ok(changed == 1)
    }

    /// Keep the first valid proposal private so recovery never asks the proposer
    /// again after seeing holdouts. The candidate and its explanation travel together.
    pub fn retain_proposal(
        &self,
        run_id: &str,
        request: &str,
        proposal: &str,
    ) -> Result<(), LedgerError> {
        self.retain_improvement_value(run_id, request, proposal, "proposal")
    }

    /// Persist the completed receipt before publishing, so retries never rerun holdouts.
    pub fn retain_evaluation(
        &self,
        run_id: &str,
        request: &str,
        evaluation: &str,
    ) -> Result<(), LedgerError> {
        self.retain_improvement_value(run_id, request, evaluation, "evaluation")
    }

    fn retain_improvement_value(
        &self,
        run_id: &str,
        request: &str,
        value: &str,
        column: &str,
    ) -> Result<(), LedgerError> {
        debug_assert!(matches!(column, "proposal" | "evaluation"));
        let mut conn = self.conn.lock().expect("run ledger mutex");
        let tx = conn.transaction()?;
        let changed = tx.execute(&format!("UPDATE run_policies SET improvement_request = $3, {column} = $1 WHERE run_id = $2 AND (improvement_request IS NULL OR improvement_request = $3) AND ({column} IS NULL OR {column} = $1) AND NOT EXISTS (SELECT 1 FROM run_policies WHERE improvement_request = $3 AND {column} IS NOT NULL AND {column} <> $1)"), duckdb::params![value, run_id, request])?;
        if changed != 1 {
            return Err(LedgerError::PolicyConflict(run_id.into()));
        }
        tx.commit()?;
        Ok(())
    }

    pub fn proposal(&self, request: &str) -> Result<Option<String>, LedgerError> {
        self.improvement_value(request, "proposal")
    }

    pub fn evaluation(&self, request: &str) -> Result<Option<String>, LedgerError> {
        self.improvement_value(request, "evaluation")
    }

    fn improvement_value(
        &self,
        request: &str,
        column: &str,
    ) -> Result<Option<String>, LedgerError> {
        debug_assert!(matches!(column, "proposal" | "evaluation"));
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut statement = conn.prepare(&format!("SELECT {column} FROM run_policies WHERE improvement_request = $1 AND {column} IS NOT NULL ORDER BY run_id LIMIT 1"))?;
        let mut rows = statement.query([request])?;
        rows.next()?
            .map(|row| row.get(0).map_err(LedgerError::Store))
            .transpose()
    }

    /// Legacy runs return None; callers must not claim they were pinned.
    pub fn policy(&self, run_id: &str) -> Result<Option<crate::RunPolicy>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare("SELECT policy FROM run_policies WHERE run_id = $1")?;
        let mut rows = stmt.query(duckdb::params![run_id])?;
        rows.next()?
            .map(|row| {
                let value: String = row.get(0)?;
                Ok(serde_json::from_str(&value)?)
            })
            .transpose()
    }

    pub fn predecessor(&self, run_id: &str) -> Result<Option<String>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt =
            conn.prepare("SELECT predecessor_run_id FROM run_predecessors WHERE run_id = $1")?;
        let mut rows = stmt.query(duckdb::params![run_id])?;
        rows.next()?
            .map(|row| row.get(0).map_err(LedgerError::from))
            .transpose()
    }

    /// This ledger's own identity: a ULID minted on first use and kept in
    /// the file. A runner restarted on the same ledger is the same runner,
    /// so it keeps the claim leases it held (#818) instead of waiting for
    /// them to lapse — a default runner id (`<host>:<pid>`) changes on every
    /// restart, the ledger does not.
    pub fn identity(&self) -> Result<String, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        conn.execute(
            "INSERT INTO ledger_meta (key, value) VALUES ('identity', $1) ON CONFLICT DO NOTHING",
            duckdb::params![ulid::Ulid::new().to_string().to_ascii_lowercase()],
        )?;
        let id = conn.query_row(
            "SELECT value FROM ledger_meta WHERE key = 'identity'",
            [],
            |r| r.get::<_, String>(0),
        )?;
        Ok(id)
    }

    /// The id of the last event a label tail has read, if any. A cursor is signed with the gateway's key, so
    /// a gateway restarted without `ESCUREL_CURSOR_KEY` refuses the stored cursor; this mark lets the tail
    /// find its place again by scanning the label instead of skipping to its end.
    pub fn tail_mark(&self, label: &str) -> Result<Option<String>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare("SELECT event_id FROM tail_marks WHERE label = $1")?;
        let mark = stmt
            .query_row(duckdb::params![label], |r| r.get::<_, String>(0))
            .map(Some)
            .or_else(|e| match e {
                duckdb::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })?;
        Ok(mark)
    }

    /// Persist the id of the last event a label tail has read (replacing the previous one).
    pub fn put_tail_mark(&self, label: &str, event_id: &str) -> Result<(), LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        conn.execute(
            "INSERT OR REPLACE INTO tail_marks (label, event_id, updated_at) VALUES ($1, $2, $3)",
            duckdb::params![label, event_id, now_iso()],
        )?;
        Ok(())
    }

    /// The persisted resume cursor for a label tail, if any.
    pub fn tail_cursor(&self, label: &str) -> Result<Option<String>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare("SELECT cursor FROM tail_cursors WHERE label = $1")?;
        let cursor = stmt
            .query_row(duckdb::params![label], |r| r.get::<_, String>(0))
            .map(Some)
            .or_else(|e| match e {
                duckdb::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })?;
        Ok(cursor)
    }

    /// Persist a label tail's resume cursor (replacing the previous one).
    pub fn put_tail_cursor(&self, label: &str, cursor: &str) -> Result<(), LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        conn.execute(
            "INSERT OR REPLACE INTO tail_cursors (label, cursor, updated_at) VALUES ($1, $2, $3)",
            duckdb::params![label, cursor, now_iso()],
        )?;
        Ok(())
    }

    /// The idempotency gate. Atomically:
    ///
    /// - If a run for `(tenant, event_id)` already exists in a terminal
    ///   state → [`LedgerDecision::AlreadyTerminal`].
    /// - Else if one exists `pending` → [`LedgerDecision::InFlight`].
    /// - Else insert a fresh `pending` row → [`LedgerDecision::Created`].
    ///
    /// Concurrency-safe: the insert uses `ON CONFLICT(tenant, event_id) DO
    /// NOTHING`, so two racing callers both attempt the insert but only one
    /// changes a row — that one returns `Created`, the loser re-reads the
    /// winner's row and returns `InFlight`/`AlreadyTerminal`. The whole
    /// check-then-insert runs in one `IMMEDIATE` transaction so the read and
    /// the write see a consistent snapshot.
    pub fn begin_run(&self, trigger: &Trigger) -> Result<LedgerDecision, LedgerError> {
        let mut conn = self.conn.lock().expect("run ledger mutex");
        let tx = conn.transaction()?;

        // Fast path: a row already exists.
        if let Some(status) = lookup_status(&tx, &trigger.tenant, &trigger.event_id)? {
            match status {
                // Idempotency-terminal: a confirmed success, a deliberate
                // dead-letter or a cancel — drop the re-delivery.
                RunStatus::Processed
                | RunStatus::DeadLetter
                | RunStatus::Cancelled
                | RunStatus::Planned => {
                    tx.commit()?;
                    return Ok(LedgerDecision::AlreadyTerminal);
                }
                // Retriable: a prior attempt failed transiently. Re-claim the
                // row (reset to `pending`, mint a fresh run id) so a re-drive /
                // poller backstop re-attempts it rather than the event wedging
                // forever (#157 reconciles the #149 failed-terminal edge).
                RunStatus::Failed => {
                    let run_id = RunId::new();
                    tx.execute("INSERT INTO run_predecessors SELECT $1, run_id FROM runs WHERE tenant = $2 AND event_id = $3",
                        duckdb::params![run_id.as_str(), trigger.tenant, trigger.event_id])?;
                    tx.execute(
                        "UPDATE runs
                            SET run_id = $1, status = 'pending',
                                produced_instance_page_id = NULL,
                                produced_version = NULL, reason = NULL,
                                updated_at = $2
                          WHERE tenant = $3 AND event_id = $4",
                        duckdb::params![
                            run_id.as_str(),
                            now_iso(),
                            trigger.tenant,
                            trigger.event_id,
                        ],
                    )?;
                    tx.commit()?;
                    return Ok(LedgerDecision::Created(run_id));
                }
                // Still pending: a concurrent/overlapping delivery — drop.
                RunStatus::Pending => {
                    tx.commit()?;
                    return Ok(LedgerDecision::InFlight);
                }
            }
        }

        // A different event, the same content, the same instance, already
        // PROCESSED.
        //
        // Deliberately only `processed`. A `pending` twin is the in-flight
        // case above for its own event id and may still fail; a `failed` one
        // is re-claimable and suppressing it would wedge the retry. Only a run
        // that actually landed proves the content is already in the corpus.
        //
        // Instance-scoped, so the same boilerplate arriving for two different
        // customers still runs twice — which is right: they are different
        // records, and the tally of what each one knows is not shared.
        //
        // **Never for a workflow step.** A plan's phases are framed by the
        // runner, so two steps of one run legitimately carry the same words —
        // a re-verify after a fix, a fan-out over one page — and they already
        // have a stronger identity than content: the deterministic `step_key`
        // event id, plus the reducer's `emitted` set. Content-deduping them
        // silently dropped phases and stalled seven real workflows.
        //
        // **A chat turn dedups on its turn key instead** (governed chat agent,
        // FR-T2/T3): `content_hash` then holds `(chat_group_id, user_msg_id)`,
        // so "yes" twice is two runs, while a second event for the SAME turn —
        // a client re-capturing after a timeout — is refused while the first
        // run is pending or done. Only a `failed` (re-claimable) run frees it.
        let prior = if trigger.chat.is_some()
            && let Some(key) = &trigger.content_hash
        {
            tx.query_row(
                "SELECT run_id FROM runs
                  WHERE tenant = $1 AND content_hash = $2 AND status <> 'failed'
                  LIMIT 1",
                duckdb::params![trigger.tenant, key],
                |r| r.get::<_, String>(0),
            )
        } else if trigger.workflow.is_none()
            && let (Some(instance), Some(hash)) = (&trigger.instance_page_id, &trigger.content_hash)
        {
            tx.query_row(
                "SELECT run_id FROM runs
                  WHERE tenant = $1 AND instance_page_id = $2
                    AND content_hash = $3 AND status = 'processed'
                  LIMIT 1",
                duckdb::params![trigger.tenant, instance, hash],
                |r| r.get::<_, String>(0),
            )
        } else {
            Err(duckdb::Error::QueryReturnedNoRows)
        };
        if let Some(prior) = prior.map(Some).or_else(|e| match e {
            duckdb::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })? {
            // Record a TERMINAL row for this event id rather than dropping it
            // bare. Without one the poller re-pulls the same inbox event every
            // tick, re-derives the same verdict and drops it again, for ever;
            // with one, the next delivery takes the `AlreadyTerminal` fast
            // path above. It also leaves the decision visible in
            // `/debug/ledger` instead of only in a log line.
            let run_id = RunId::new();
            let now = now_iso();
            tx.execute(
                "INSERT INTO runs
                     (run_id, tenant, event_id, instance_page_id, content_hash,
                      status, depth, root_event_id, created_at, updated_at, reason)
                 VALUES ($1, $2, $3, $4, $5, 'dead_letter', $6, $7, $8, $8, 'duplicate_content')
                 ON CONFLICT(tenant, event_id) DO NOTHING",
                duckdb::params![
                    run_id.as_str(),
                    trigger.tenant,
                    trigger.event_id,
                    trigger.instance_page_id,
                    trigger.content_hash,
                    trigger.lineage.depth,
                    trigger.lineage.root_event_id,
                    now,
                ],
            )?;
            tx.commit()?;
            return Ok(LedgerDecision::DuplicateContent(RunId(prior)));
        }

        // No row yet: try to claim it. ON CONFLICT DO NOTHING means a
        // racing winner who committed between our read and this insert wins;
        // we detect that by the changed-row count.
        let run_id = RunId::new();
        let now = now_iso();
        let changed = tx.execute(
            "INSERT INTO runs
                 (run_id, tenant, event_id, instance_page_id, content_hash,
                  status, depth, root_event_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, 'pending', $6, $7, $8, $8)
             ON CONFLICT(tenant, event_id) DO NOTHING",
            duckdb::params![
                run_id.as_str(),
                trigger.tenant,
                trigger.event_id,
                trigger.instance_page_id,
                trigger.content_hash,
                trigger.lineage.depth,
                trigger.lineage.root_event_id,
                now,
            ],
        )?;

        if changed == 1 {
            tx.commit()?;
            return Ok(LedgerDecision::Created(run_id));
        }

        // Lost the race: someone else inserted between our read and our
        // insert. Re-read their row to classify the drop.
        let status =
            lookup_status(&tx, &trigger.tenant, &trigger.event_id)?.unwrap_or(RunStatus::Pending);
        tx.commit()?;
        Ok(if status.is_terminal() {
            LedgerDecision::AlreadyTerminal
        } else {
            LedgerDecision::InFlight
        })
    }

    /// Move a run to a terminal `status` and bump `updated_at`.
    pub fn mark(&self, run_id: &RunId, status: RunStatus) -> Result<(), LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let changed = conn.execute(
            "UPDATE runs SET status = $1, updated_at = $2 WHERE run_id = $3",
            duckdb::params![status.as_str(), now_iso(), run_id.as_str()],
        )?;
        if changed == 0 {
            return Err(LedgerError::NotFound(run_id.0.clone()));
        }
        Ok(())
    }

    /// Complete a run: move it to a terminal `status` **and** record the
    /// produced instance + its confirmed version (#155). The reconciler calls
    /// this on success with the read-back `(instance, version)`; on a failed
    /// run `produced` is `None` and only the status moves. Idempotent in the
    /// sense that re-completing overwrites the same terminal facts.
    pub fn complete(
        &self,
        run_id: &RunId,
        status: RunStatus,
        produced: Option<(&str, &str)>,
    ) -> Result<(), LedgerError> {
        let (instance, version) = match produced {
            Some((i, v)) => (Some(i), Some(v)),
            None => (None, None),
        };
        let conn = self.conn.lock().expect("run ledger mutex");
        let changed = conn.execute(
            "UPDATE runs
                SET status = $1,
                    produced_instance_page_id = $2,
                    produced_version = $3,
                    updated_at = $4
              WHERE run_id = $5",
            duckdb::params![
                status.as_str(),
                instance,
                version,
                now_iso(),
                run_id.as_str()
            ],
        )?;
        if changed == 0 {
            return Err(LedgerError::NotFound(run_id.0.clone()));
        }
        Ok(())
    }

    /// Dead-letter a run: move it to [`RunStatus::DeadLetter`] and record the
    /// loop-control `reason` (#157). Terminal and deliberate — only a DLQ
    /// requeue overrides it.
    pub fn dead_letter(&self, run_id: &RunId, reason: DeadLetterReason) -> Result<(), LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let changed = conn.execute(
            "UPDATE runs SET status = $1, reason = $2, updated_at = $3 WHERE run_id = $4",
            duckdb::params![
                RunStatus::DeadLetter.as_str(),
                reason.as_str(),
                now_iso(),
                run_id.as_str()
            ],
        )?;
        if changed == 0 {
            return Err(LedgerError::NotFound(run_id.0.clone()));
        }
        Ok(())
    }

    /// Count the runs sharing a `root_event_id` for a tenant — the per-root
    /// run budget the loop-control gate debits (#157). Counts every row in the
    /// cascade tree, in any status, so a runaway chain is caught regardless of
    /// where its hops landed.
    pub fn count_runs_for_root(
        &self,
        tenant: &str,
        root_event_id: &str,
    ) -> Result<u64, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs WHERE tenant = $1 AND root_event_id = $2",
            duckdb::params![tenant, root_event_id],
            |r| r.get(0),
        )?;
        Ok(n as u64)
    }

    /// Fetch a run row by `(tenant, event_id)`, if present.
    pub fn get_run(&self, tenant: &str, event_id: &str) -> Result<Option<RunRecord>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare(
            "SELECT run_id, tenant, event_id, instance_page_id, content_hash,
                    produced_instance_page_id, produced_version,
                    status, depth, root_event_id, reason
             FROM runs WHERE tenant = $1 AND event_id = $2",
        )?;
        let row = stmt
            .query_row(duckdb::params![tenant, event_id], |r| {
                let status_str: String = r.get(7)?;
                Ok(RunRecord {
                    run_id: r.get(0)?,
                    tenant: r.get(1)?,
                    event_id: r.get(2)?,
                    instance_page_id: r.get(3)?,
                    content_hash: r.get(4)?,
                    produced_instance_page_id: r.get(5)?,
                    produced_version: r.get(6)?,
                    status: RunStatus::from_str(&status_str).unwrap_or(RunStatus::Pending),
                    depth: r.get(8)?,
                    root_event_id: r.get(9)?,
                    reason: r.get(10)?,
                })
            })
            .ok();
        Ok(row)
    }

    /// A run by its id, any status (the control subscriber holds a run id,
    /// not the event it answers).
    pub fn find_run(&self, run_id: &str) -> Result<Option<RunRecord>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare(
            "SELECT run_id, tenant, event_id, instance_page_id, content_hash,
                    produced_instance_page_id, produced_version,
                    status, depth, root_event_id, reason
             FROM runs WHERE run_id = $1",
        )?;
        let row = stmt
            .query_row(duckdb::params![run_id], |r| {
                let status_str: String = r.get(7)?;
                Ok(RunRecord {
                    run_id: r.get(0)?,
                    tenant: r.get(1)?,
                    event_id: r.get(2)?,
                    instance_page_id: r.get(3)?,
                    content_hash: r.get(4)?,
                    produced_instance_page_id: r.get(5)?,
                    produced_version: r.get(6)?,
                    status: RunStatus::from_str(&status_str).unwrap_or(RunStatus::Pending),
                    depth: r.get(8)?,
                    root_event_id: r.get(9)?,
                    reason: r.get(10)?,
                })
            })
            .ok();
        Ok(row)
    }

    /// Re-drive a run at a non-success terminal — `failed`, `cancelled` or
    /// `dead_letter` — under a fresh run id (a `retry` control, workbench
    /// backend P2-3b). The row goes back to `pending`, exactly like a DLQ
    /// requeue; the caller enqueues the trigger. A run that is `pending`
    /// or `processed` is not retriable and reads as not found.
    pub fn retry_run(&self, run_id: &str) -> Result<(String, String), LedgerError> {
        let mut guard = self.conn.lock().expect("run ledger mutex");
        let conn = guard.transaction()?;
        let (tenant, event_id): (String, String) = conn
            .query_row(
                "SELECT tenant, event_id FROM runs
                  WHERE run_id = $1 AND status IN ($2, $3, $4)",
                duckdb::params![
                    run_id,
                    RunStatus::Failed.as_str(),
                    RunStatus::Cancelled.as_str(),
                    RunStatus::DeadLetter.as_str()
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| LedgerError::NotFound(format!("{run_id} (at a retriable terminal)")))?;
        let fresh = RunId::new();
        conn.execute(
            "INSERT INTO run_predecessors VALUES ($1, $2)",
            duckdb::params![fresh.as_str(), run_id],
        )?;
        conn.execute(
            "UPDATE runs
                SET run_id = $1, status = 'pending',
                    produced_instance_page_id = NULL,
                    produced_version = NULL, reason = NULL,
                    updated_at = $2
              WHERE run_id = $3",
            duckdb::params![fresh.as_str(), now_iso(), run_id],
        )?;
        conn.commit()?;
        Ok((tenant, event_id))
    }

    /// Total run rows for a tenant (any status). Backs the integration
    /// test's "exactly one run row" assertion.
    pub fn count_runs(&self, tenant: &str) -> Result<u64, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs WHERE tenant = $1",
            duckdb::params![tenant],
            |r| r.get(0),
        )?;
        Ok(n as u64)
    }

    /// Number of status-count queries executed against this ledger.
    pub fn status_query_count(&self) -> u64 {
        self.status_queries.load(Ordering::Relaxed)
    }

    /// Aggregate counts for every [`RunStatus`] plus `total` in a single
    /// `GROUP BY status` ledger query.
    pub fn count_all_statuses(&self) -> Result<RunStatusCounts, LedgerError> {
        self.status_queries.fetch_add(1, Ordering::Relaxed);
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM runs GROUP BY status")?;
        let mut counts = RunStatusCounts::default();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (status_str, raw_n) = row?;
            let n = u64::try_from(raw_n).unwrap_or(0);
            counts.total = counts.total.saturating_add(n);
            match RunStatus::from_str(&status_str) {
                Some(RunStatus::Pending) => counts.pending = counts.pending.saturating_add(n),
                Some(RunStatus::Processed) => {
                    counts.processed = counts.processed.saturating_add(n);
                }
                Some(RunStatus::Failed) => counts.failed = counts.failed.saturating_add(n),
                Some(RunStatus::DeadLetter) => {
                    counts.dead_letter = counts.dead_letter.saturating_add(n);
                }
                Some(RunStatus::Cancelled) => {
                    counts.cancelled = counts.cancelled.saturating_add(n);
                }
                Some(RunStatus::Planned) => counts.planned = counts.planned.saturating_add(n),
                None => {}
            }
        }
        Ok(counts)
    }

    /// Total run rows across all tenants (any status). The single-tenant
    /// runner uses this for its tenant-agnostic `/debug/ledger` surface.
    pub fn count_all_runs(&self) -> Result<u64, LedgerError> {
        self.status_queries.fetch_add(1, Ordering::Relaxed);
        let conn = self.conn.lock().expect("run ledger mutex");
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM runs", [], |r| r.get(0))?;
        Ok(n as u64)
    }

    /// Run rows across all tenants in a given status. Pairs with
    /// [`Self::count_all_runs`] for the `/debug/ledger` surface.
    pub fn count_all_by_status(&self, status: RunStatus) -> Result<u64, LedgerError> {
        self.status_queries.fetch_add(1, Ordering::Relaxed);
        let conn = self.conn.lock().expect("run ledger mutex");
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs WHERE status = $1",
            duckdb::params![status.as_str()],
            |r| r.get(0),
        )?;
        Ok(n as u64)
    }

    /// List every dead-lettered run, newest first — the operator DLQ surface
    /// (#158). Each entry carries the run id, tenant, originating event, the
    /// produced instance (if any), and the dead-letter reason, so an operator
    /// can triage and re-drive.
    pub fn list_dead_letters(&self) -> Result<Vec<RunRecord>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare(
            "SELECT run_id, tenant, event_id, instance_page_id, content_hash,
                    produced_instance_page_id, produced_version,
                    status, depth, root_event_id, reason
             FROM runs WHERE status = $1
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt
            .query_map(duckdb::params![RunStatus::DeadLetter.as_str()], |r| {
                let status_str: String = r.get(7)?;
                Ok(RunRecord {
                    run_id: r.get(0)?,
                    tenant: r.get(1)?,
                    event_id: r.get(2)?,
                    instance_page_id: r.get(3)?,
                    content_hash: r.get(4)?,
                    produced_instance_page_id: r.get(5)?,
                    produced_version: r.get(6)?,
                    status: RunStatus::from_str(&status_str).unwrap_or(RunStatus::DeadLetter),
                    depth: r.get(8)?,
                    root_event_id: r.get(9)?,
                    reason: r.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Clear a dead-lettered run's terminal block so its originating event can
    /// be re-driven — the DLQ **requeue** path (#158). The row is reset to
    /// `pending` with a fresh `run_id` (and its prior produced/reason fields
    /// cleared), so the next `begin_run` for that `(tenant, event_id)` no longer
    /// reports `AlreadyTerminal`. Looks the run up by `run_id`; returns the
    /// `(tenant, event_id)` it cleared so the caller can re-enqueue a trigger.
    ///
    /// Only a `dead_letter` row is requeued — a `processed`/`pending`/`failed`
    /// row is left untouched and reported via [`LedgerError::NotFound`] (the
    /// operator requeues a dead-letter, nothing else).
    pub fn requeue_dead_letter(&self, run_id: &str) -> Result<(String, String), LedgerError> {
        let mut guard = self.conn.lock().expect("run ledger mutex");
        let conn = guard.transaction()?;
        let (tenant, event_id): (String, String) = conn
            .query_row(
                "SELECT tenant, event_id FROM runs WHERE run_id = $1 AND status = $2",
                duckdb::params![run_id, RunStatus::DeadLetter.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| LedgerError::NotFound(run_id.to_owned()))?;
        let fresh = RunId::new();
        conn.execute(
            "INSERT INTO run_predecessors VALUES ($1, $2)",
            duckdb::params![fresh.as_str(), run_id],
        )?;
        conn.execute(
            "UPDATE runs
                SET run_id = $1, status = 'pending',
                    produced_instance_page_id = NULL,
                    produced_version = NULL, reason = NULL,
                    updated_at = $2
              WHERE run_id = $3",
            duckdb::params![fresh.as_str(), now_iso(), run_id],
        )?;
        conn.commit()?;
        Ok((tenant, event_id))
    }

    /// Requeue a dead-lettered run found by its originating `(tenant,
    /// event_id)` (the operator may hold the event id, not the run id). Same
    /// semantics as [`Self::requeue_dead_letter`].
    pub fn requeue_dead_letter_by_event(
        &self,
        tenant: &str,
        event_id: &str,
    ) -> Result<String, LedgerError> {
        let mut guard = self.conn.lock().expect("run ledger mutex");
        let conn = guard.transaction()?;
        let _existing: String = conn
            .query_row(
                "SELECT run_id FROM runs
                  WHERE tenant = $1 AND event_id = $2 AND status = $3",
                duckdb::params![tenant, event_id, RunStatus::DeadLetter.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| LedgerError::NotFound(format!("{tenant}/{event_id}")))?;
        let fresh = RunId::new();
        conn.execute(
            "INSERT INTO run_predecessors VALUES ($1, $2)",
            duckdb::params![fresh.as_str(), _existing],
        )?;
        conn.execute(
            "UPDATE runs
                SET run_id = $1, status = 'pending',
                    produced_instance_page_id = NULL,
                    produced_version = NULL, reason = NULL,
                    updated_at = $2
              WHERE tenant = $3 AND event_id = $4",
            duckdb::params![fresh.as_str(), now_iso(), tenant, event_id],
        )?;
        conn.commit()?;
        Ok(fresh.0)
    }

    /// Every `pending` (in-flight) run across all tenants — the basis of
    /// crash recovery (#158). On restart the runner re-confirms each of these
    /// by read-back: a landed effect is marked `processed`, an unconfirmed one
    /// is reset to retriable so the poller backstops it.
    pub fn list_pending(&self) -> Result<Vec<RunRecord>, LedgerError> {
        let conn = self.conn.lock().expect("run ledger mutex");
        let mut stmt = conn.prepare(
            "SELECT run_id, tenant, event_id, instance_page_id, content_hash,
                    produced_instance_page_id, produced_version,
                    status, depth, root_event_id, reason
             FROM runs WHERE status = $1",
        )?;
        let rows = stmt
            .query_map(duckdb::params![RunStatus::Pending.as_str()], |r| {
                let status_str: String = r.get(7)?;
                Ok(RunRecord {
                    run_id: r.get(0)?,
                    tenant: r.get(1)?,
                    event_id: r.get(2)?,
                    instance_page_id: r.get(3)?,
                    content_hash: r.get(4)?,
                    produced_instance_page_id: r.get(5)?,
                    produced_version: r.get(6)?,
                    status: RunStatus::from_str(&status_str).unwrap_or(RunStatus::Pending),
                    depth: r.get(8)?,
                    root_event_id: r.get(9)?,
                    reason: r.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

/// Add a nullable `TEXT` column to `runs` if it is not already present.
/// SQLite has no `ADD COLUMN IF NOT EXISTS`, so we attempt the `ALTER` and
/// treat the "duplicate column name" error as a successful no-op — that is
/// what makes re-opening an already-migrated ledger file idempotent.
/// If `path` holds a SQLite file (or does not exist while its `.sqlite`
/// sibling — the old default name — does), move that file aside and return
/// where it now is, so `open` can create the DuckDB file at `path` and
/// import from it. `None` when there is nothing to import.
fn legacy_sqlite_at(path: &Path) -> Option<std::path::PathBuf> {
    fn is_sqlite(p: &Path) -> bool {
        std::fs::File::open(p)
            .and_then(|mut f| {
                use std::io::Read as _;
                let mut head = [0u8; 16];
                f.read_exact(&mut head)
                    .map(|()| head.starts_with(b"SQLite format 3\0"))
            })
            .unwrap_or(false)
    }
    let candidate = if path.exists() {
        if is_sqlite(path) {
            Some(path.to_path_buf())
        } else {
            None
        }
    } else {
        let sibling = path.with_extension("sqlite");
        (sibling != path && is_sqlite(&sibling)).then_some(sibling)
    }?;
    let aside = candidate.with_extension("sqlite.legacy");
    std::fs::rename(&candidate, &aside).ok()?;
    Some(aside)
}

/// Copy every run row out of a SQLite-era ledger through DuckDB's `sqlite`
/// extension. Fails closed: a ledger that cannot be imported is a boot
/// failure, never an empty ledger.
fn import_legacy_sqlite(conn: &Connection, legacy: &Path) -> Result<(), LedgerError> {
    let fail = |e: duckdb::Error| LedgerError::LegacyImport {
        path: legacy.display().to_string(),
        reason: e.to_string(),
    };
    let quoted = legacy.display().to_string().replace('\'', "''");
    conn.execute_batch("INSTALL sqlite; LOAD sqlite;")
        .map_err(fail)?;
    conn.execute_batch(&format!(
        "ATTACH '{quoted}' AS legacy_ledger (TYPE sqlite);"
    ))
    .map_err(fail)?;
    // The legacy table may lack the columns later migrations added; take
    // what it has by name and let the rest default.
    let mut stmt = conn
        .prepare(
            "SELECT column_name FROM information_schema.columns \
             WHERE table_catalog = 'legacy_ledger' AND table_name = 'runs'",
        )
        .map_err(fail)?;
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(fail)?
        .collect::<Result<_, _>>()
        .map_err(fail)?;
    drop(stmt);
    let known = [
        "run_id",
        "tenant",
        "event_id",
        "instance_page_id",
        "content_hash",
        "status",
        "depth",
        "root_event_id",
        "created_at",
        "updated_at",
        "produced_instance_page_id",
        "produced_version",
        "reason",
    ];
    let take: Vec<&str> = known
        .iter()
        .copied()
        .filter(|k| cols.iter().any(|c| c == k))
        .collect();
    if take.is_empty() {
        return Err(LedgerError::LegacyImport {
            path: legacy.display().to_string(),
            reason: "no `runs` table with known columns".to_owned(),
        });
    }
    let list = take.join(", ");
    let imported = conn
        .execute(
            &format!("INSERT INTO runs ({list}) SELECT {list} FROM legacy_ledger.runs"),
            [],
        )
        .map_err(fail)?;
    conn.execute_batch("DETACH legacy_ledger;").map_err(fail)?;
    tracing::info!(
        target: "escurel_runner",
        legacy = %legacy.display(),
        imported,
        "run ledger: imported the SQLite-era ledger into DuckDB (legacy file kept aside)"
    );
    Ok(())
}

fn add_column_if_missing(conn: &Connection, column: &str) -> Result<(), LedgerError> {
    let sql = format!("ALTER TABLE runs ADD COLUMN {column} TEXT");
    match conn.execute(&sql, []) {
        Ok(_) => Ok(()),
        Err(e) if e.to_string().contains("already exists") => Ok(()),
        Err(e) => Err(LedgerError::Store(e)),
    }
}

/// Look up the status of a `(tenant, event_id)` row within a transaction.
fn lookup_status(
    conn: &Connection,
    tenant: &str,
    event_id: &str,
) -> Result<Option<RunStatus>, LedgerError> {
    let mut stmt = conn.prepare("SELECT status FROM runs WHERE tenant = $1 AND event_id = $2")?;
    let status: Option<String> = stmt
        .query_row(duckdb::params![tenant, event_id], |r| r.get(0))
        .ok();
    Ok(status.and_then(|s| RunStatus::from_str(&s)))
}

/// An ISO-8601-ish UTC timestamp (seconds + nanos since the epoch as a
/// sortable string). We avoid pulling `chrono` into the lean runner core;
/// the ledger only needs a monotone, sortable created/updated marker.
fn now_iso() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:09}", now.as_secs(), now.subsec_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lineage;

    #[test]
    fn proposal_reservations_survive_crash_and_run_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private/ledger.duckdb");
        let policy = crate::RunPolicy {
            skill: crate::SkillContract::default(),
            harness: "echo".into(),
            model: None,
            thinking: None,
            agent: None,
        };
        let ledger = Ledger::open(&path).unwrap();
        ledger.capture_policy("old", &policy).unwrap();
        assert!(ledger.reserve_proposal("old", "request", 2).unwrap());
        drop(ledger); // The provider may have billed before the process crashed.
        let ledger = Ledger::open(&path).unwrap();
        ledger.capture_policy("new", &policy).unwrap();
        assert!(ledger.reserve_proposal("new", "request", 2).unwrap());
        assert!(!ledger.reserve_proposal("new", "request", 2).unwrap());
        assert!(!ledger.reserve_proposal("missing", "other", 2).unwrap());
        ledger
            .retain_proposal("new", "request", "candidate+reason")
            .unwrap();
        assert!(
            ledger
                .retain_proposal("old", "request", "different")
                .is_err()
        );
        assert!(
            ledger
                .retain_proposal("new", "request", "replacement")
                .is_err()
        );
        drop(ledger);
        let ledger = Ledger::open(&path).unwrap();
        assert_eq!(
            ledger.proposal("request").unwrap().as_deref(),
            Some("candidate+reason")
        );
        ledger
            .retain_evaluation("new", "request", "receipt")
            .unwrap();
        assert!(
            ledger
                .retain_evaluation("old", "request", "replacement")
                .is_err()
        );
        drop(ledger);
        assert_eq!(
            Ledger::open(&path)
                .unwrap()
                .evaluation("request")
                .unwrap()
                .as_deref(),
            Some("receipt")
        );
    }

    #[test]
    fn captured_policy_is_immutable_and_never_silently_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::open(dir.path().join("private/ledger.duckdb")).unwrap();
        let mut policy = crate::RunPolicy {
            skill: crate::SkillContract::default(),
            harness: "echo".into(),
            model: None,
            thinking: None,
            agent: None,
        };
        ledger.capture_policy("run", &policy).unwrap();
        ledger.capture_policy("run", &policy).unwrap();
        policy.harness = "codex".into();
        assert!(
            ledger.capture_policy("run", &policy).is_err(),
            "must refuse to run with a different policy from the durable record"
        );
        assert_eq!(ledger.policy("run").unwrap().unwrap().harness, "echo");
    }

    #[cfg(unix)]
    #[test]
    fn private_policies_require_an_owner_only_parent_without_chmodding_shared_directories() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("shared");
        std::fs::create_dir(&parent).unwrap();
        std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o755)).unwrap();
        let ledger = Ledger::open(parent.join("ledger.duckdb")).unwrap();
        let policy = crate::RunPolicy {
            skill: crate::SkillContract::default(),
            harness: "echo".into(),
            model: None,
            thinking: None,
            agent: None,
        };
        assert!(matches!(
            ledger.capture_policy("r", &policy),
            Err(LedgerError::UnprotectedDirectory(_))
        ));
        assert_eq!(
            std::fs::metadata(&parent).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert!(ledger.policy("r").unwrap().is_none());
        let private = root.path().join("new-private");
        let private_ledger = Ledger::open(private.join("ledger.duckdb")).unwrap();
        private_ledger.capture_policy("r", &policy).unwrap();
        assert_eq!(
            std::fs::metadata(private).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    fn trigger(event_id: &str) -> Trigger {
        Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".to_owned(),
            event_id: event_id.to_owned(),
            label_skill: "note".to_owned(),
            instance_page_id: None,
            lineage: Lineage::root(event_id),
            workflow: None,
            content_hash: None,
        }
    }

    /// The same material, captured twice, does not run twice — and the ways
    /// it must NOT fire are the point of the test.
    ///
    /// `(tenant, event_id)` idempotency never covered this: a thread forwarded
    /// again, or an upstream replaying with a fresh id, arrives as a genuinely
    /// new event and used to cost a second model call and a second fold of the
    /// same content.
    #[test]
    fn identical_content_folded_into_the_same_instance_does_not_run_twice() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ledger = Ledger::open(dir.path().join("l.sqlite").to_str().unwrap()).expect("open");

        let with = |event_id: &str, instance: Option<&str>, hash: Option<&str>| Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".to_owned(),
            event_id: event_id.to_owned(),
            label_skill: "email".to_owned(),
            instance_page_id: instance.map(str::to_owned),
            lineage: Lineage::root(event_id),
            workflow: None,
            content_hash: hash.map(str::to_owned),
        };
        let page = Some("markdown/instances/email/thread-1.md");
        let hash = Some("sha256:deadbeef");

        // The first capture runs and lands.
        let LedgerDecision::Created(first) =
            ledger.begin_run(&with("E1", page, hash)).expect("begin")
        else {
            panic!("the first capture must run");
        };
        ledger.mark(&first, RunStatus::Processed).expect("mark");

        // The same thread, forwarded again: a new event id, same content, same
        // instance.
        assert!(
            matches!(
                ledger.begin_run(&with("E2", page, hash)).expect("begin"),
                LedgerDecision::DuplicateContent(prior) if prior == first
            ),
            "a re-capture of folded content must not run again, and must name \
             the run that did the work"
        );
        // …and it left a terminal row of its own, or the poller would re-pull
        // that inbox event and re-decide it every tick, for ever.
        assert!(matches!(
            ledger.begin_run(&with("E2", page, hash)).expect("begin"),
            LedgerDecision::AlreadyTerminal
        ));

        // CONTROL 1: the same content for a DIFFERENT instance still runs.
        // Two customers can receive the same boilerplate, and each record
        // knows it independently.
        assert!(matches!(
            ledger
                .begin_run(&with(
                    "E3",
                    Some("markdown/instances/email/thread-2.md"),
                    hash
                ))
                .expect("begin"),
            LedgerDecision::Created(_)
        ));

        // CONTROL 2: different content for the same instance still runs.
        assert!(matches!(
            ledger
                .begin_run(&with("E4", page, Some("sha256:0ther")))
                .expect("begin"),
            LedgerDecision::Created(_)
        ));

        // CONTROL 3: a FAILED twin must not suppress its own retry — the
        // dedup keys on `processed` only, or a transient failure would wedge
        // the event for ever.
        let LedgerDecision::Created(failed) = ledger
            .begin_run(&with(
                "E5",
                Some("markdown/instances/email/thread-3.md"),
                Some("sha256:f"),
            ))
            .expect("begin")
        else {
            panic!("control");
        };
        ledger.mark(&failed, RunStatus::Failed).expect("mark");
        assert!(
            matches!(
                ledger
                    .begin_run(&with(
                        "E6",
                        Some("markdown/instances/email/thread-3.md"),
                        Some("sha256:f")
                    ))
                    .expect("begin"),
                LedgerDecision::Created(_)
            ),
            "only a run that LANDED proves the content is already in the corpus"
        );

        // CONTROL 4: no hash (a trigger built without the event body) means no
        // content dedup at all — the event-id idempotency still applies.
        assert!(matches!(
            ledger.begin_run(&with("E7", page, None)).expect("begin"),
            LedgerDecision::Created(_)
        ));

        // CONTROL 5: a WORKFLOW step is never content-deduped. The runner
        // frames a plan's phases, so two steps of one run legitimately say the
        // same thing — a re-verify after a fix reads exactly like the verify
        // before it — and they already have a stronger identity in the
        // deterministic step id. Suppressing them stalled seven real
        // workflows before this guard existed.
        let mut step = with("E8", page, hash);
        step.workflow = Some(escurel_types::WorkflowProvenance {
            run: "markdown/instances/workflow-run/r1.md".to_owned(),
            wf_skill: "eval".to_owned(),
            phase: "verify".to_owned(),
            step: "E8".to_owned(),
            ..Default::default()
        });
        assert!(
            matches!(
                ledger.begin_run(&step).expect("begin"),
                LedgerDecision::Created(_)
            ),
            "a workflow step must run even when its content repeats"
        );
    }

    #[test]
    fn a_tail_mark_round_trips_and_survives_reopen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ledger.duckdb");
        {
            let ledger = Ledger::open(&path).expect("open");
            assert_eq!(ledger.tail_mark("escurel:review").expect("get"), None);
            ledger.put_tail_mark("escurel:review", "e1").expect("put");
            ledger
                .put_tail_mark("escurel:review", "e2")
                .expect("replace");
        }
        let reopened = Ledger::open(&path).expect("re-open");
        assert_eq!(
            reopened
                .tail_mark("escurel:review")
                .expect("get")
                .as_deref(),
            Some("e2")
        );
        assert_eq!(
            reopened.tail_mark("escurel:run-control").expect("get"),
            None
        );
    }

    /// The ledger is a DuckDB file (owner decision 2026-09-22: escurel uses
    /// DuckDB everywhere; the runner epic's SQLite was a deviation).
    #[test]
    fn a_tail_cursor_round_trips_and_survives_reopen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ledger.duckdb");
        {
            let ledger = Ledger::open(&path).expect("open");
            assert_eq!(
                ledger.tail_cursor("escurel:run-control").expect("get"),
                None
            );
            ledger
                .put_tail_cursor("escurel:run-control", "c1")
                .expect("put");
            ledger
                .put_tail_cursor("escurel:run-control", "c2")
                .expect("replace");
            assert_eq!(
                ledger
                    .tail_cursor("escurel:run-control")
                    .expect("get")
                    .as_deref(),
                Some("c2")
            );
        }
        let reopened = Ledger::open(&path).expect("re-open");
        assert_eq!(
            reopened
                .tail_cursor("escurel:run-control")
                .expect("get")
                .as_deref(),
            Some("c2")
        );
        assert_eq!(reopened.tail_cursor("escurel:review").expect("get"), None);
    }

    #[test]
    fn the_ledger_is_a_duckdb_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ledger.duckdb");
        {
            let ledger = Ledger::open(&path).expect("open");
            let t = trigger("evt-duck");
            assert!(matches!(
                ledger.begin_run(&t),
                Ok(LedgerDecision::Created(_))
            ));
        }
        let head = std::fs::read(&path).expect("read");
        assert_eq!(
            &head[8..12],
            b"DUCK",
            "a DuckDB file carries `DUCK` at offset 8"
        );
    }

    /// A ledger file written by the SQLite-era runner is imported ONCE on
    /// open: every row survives (idempotency history must not be lost), the
    /// path now holds a DuckDB file, and the legacy file is kept aside.
    #[test]
    fn a_legacy_sqlite_ledger_is_imported_once_on_open() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ledger.sqlite");
        std::fs::copy(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/legacy-ledger.sqlite"
            ),
            &path,
        )
        .expect("fixture");
        let ledger = Ledger::open(&path).expect("open imports the legacy ledger");
        assert_eq!(
            ledger.count_all_runs().expect("count"),
            2,
            "both legacy rows imported"
        );
        assert_eq!(
            ledger
                .count_all_by_status(RunStatus::Processed)
                .expect("count"),
            1
        );
        assert_eq!(
            ledger
                .count_all_by_status(RunStatus::Pending)
                .expect("count"),
            1
        );
        let pending = ledger.list_pending().expect("pending");
        assert_eq!(pending.len(), 1);
        assert!(!pending[0].tenant.is_empty() && !pending[0].event_id.is_empty());
        drop(ledger);
        let head = std::fs::read(&path).expect("read");
        assert_eq!(&head[8..12], b"DUCK", "the path now holds a DuckDB file");
        let legacy = path.with_extension("sqlite.legacy");
        assert!(
            legacy.exists(),
            "the legacy file is kept aside, not deleted"
        );
        // Re-open: no second import, same rows.
        let reopened = Ledger::open(&path).expect("re-open");
        assert_eq!(reopened.count_all_runs().expect("count"), 2);
    }

    /// The #149 core DoD, against a **real DuckDB file in a tempdir** (not
    /// `:memory:`, so the persistence case is genuine):
    /// - `begin_run(A)` → Created; mark processed; `begin_run(A)` →
    ///   AlreadyTerminal (idempotency).
    /// - `begin_run(B)` → Created (distinct event).
    /// - drop + re-open the SAME file → `begin_run(A)` still AlreadyTerminal
    ///   (durable across a process restart).
    #[test]
    fn idempotency_survives_reopen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ledger.sqlite");

        let run_a = {
            let ledger = Ledger::open(&path).expect("open ledger");

            let decision = ledger.begin_run(&trigger("A")).expect("begin A");
            let run_a = match decision {
                LedgerDecision::Created(id) => id,
                other => panic!("first begin_run(A) must Create, got {other:?}"),
            };

            // In-flight: a second begin_run while A is still pending drops.
            assert_eq!(
                ledger.begin_run(&trigger("A")).expect("begin A again"),
                LedgerDecision::InFlight,
                "a pending run must report InFlight, not create a duplicate"
            );

            ledger.mark(&run_a, RunStatus::Processed).expect("mark A");

            // Idempotency: now terminal, a re-delivery drops as AlreadyTerminal.
            assert_eq!(
                ledger
                    .begin_run(&trigger("A"))
                    .expect("begin A post-terminal"),
                LedgerDecision::AlreadyTerminal,
                "a terminal run must report AlreadyTerminal (idempotency)"
            );

            // A distinct event still creates.
            assert!(
                matches!(
                    ledger.begin_run(&trigger("B")).expect("begin B"),
                    LedgerDecision::Created(_)
                ),
                "a distinct event must Create its own run"
            );

            run_a
        }; // <- Ledger dropped here, closing the SQLite connection.
        let _ = run_a;

        // Re-open the SAME file: the terminal A row must persist.
        let reopened = Ledger::open(&path).expect("re-open ledger");
        assert_eq!(
            reopened
                .begin_run(&trigger("A"))
                .expect("begin A after reopen"),
            LedgerDecision::AlreadyTerminal,
            "the terminal A row must survive a process restart (durable)"
        );
        // Exactly one run row per event id.
        assert_eq!(reopened.count_runs("acme").expect("count"), 2);
    }

    /// Two racing `begin_run(A)` calls must yield exactly one `Created`.
    #[test]
    fn concurrent_begin_run_creates_exactly_one() {
        use std::sync::Arc;
        use std::thread;

        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("race.sqlite");
        let ledger = Arc::new(Ledger::open(&path).expect("open ledger"));

        let n = 8;
        let barrier = Arc::new(std::sync::Barrier::new(n));
        let handles: Vec<_> = (0..n)
            .map(|_| {
                let ledger = Arc::clone(&ledger);
                let barrier = Arc::clone(&barrier);
                thread::spawn(move || {
                    barrier.wait();
                    ledger.begin_run(&trigger("A")).expect("begin race")
                })
            })
            .collect();

        let created = handles
            .into_iter()
            .map(|h| h.join().expect("join"))
            .filter(|d| matches!(d, LedgerDecision::Created(_)))
            .count();
        assert_eq!(
            created, 1,
            "exactly one racing begin_run must Create; the rest must drop"
        );
        assert_eq!(ledger.count_runs("acme").expect("count"), 1);
    }

    #[test]
    fn mark_unknown_run_is_not_found() {
        let ledger = Ledger::open_in_memory().expect("open");
        let err = ledger
            .mark(&RunId("nope".to_owned()), RunStatus::Processed)
            .expect_err("marking a missing run must error");
        assert!(matches!(err, LedgerError::NotFound(_)));
    }

    #[test]
    fn complete_records_produced_instance_and_version() {
        // A completed run stores the read-back instance + version alongside
        // the terminal status, surviving a re-open of the real sqlite file.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("complete.sqlite");
        let run_id = {
            let ledger = Ledger::open(&path).expect("open");
            let id = match ledger.begin_run(&trigger("D")).expect("begin D") {
                LedgerDecision::Created(id) => id,
                other => panic!("expected Created, got {other:?}"),
            };
            ledger
                .complete(&id, RunStatus::Processed, Some(("inst-7", "sha256:abc")))
                .expect("complete D");
            id
        };
        let _ = run_id;

        let reopened = Ledger::open(&path).expect("re-open");
        let rec = reopened
            .get_run("acme", "D")
            .expect("get")
            .expect("present");
        assert_eq!(rec.status, RunStatus::Processed);
        assert_eq!(rec.produced_instance_page_id, Some("inst-7".to_owned()));
        assert_eq!(rec.produced_version, Some("sha256:abc".to_owned()));
        assert_eq!(
            reopened
                .count_all_by_status(RunStatus::Processed)
                .expect("count"),
            1
        );
    }

    #[test]
    fn complete_failed_leaves_produced_fields_null() {
        let ledger = Ledger::open_in_memory().expect("open");
        let id = match ledger.begin_run(&trigger("E")).expect("begin E") {
            LedgerDecision::Created(id) => id,
            other => panic!("expected Created, got {other:?}"),
        };
        ledger
            .complete(&id, RunStatus::Failed, None)
            .expect("complete failed");
        let rec = ledger.get_run("acme", "E").expect("get").expect("present");
        assert_eq!(rec.status, RunStatus::Failed);
        assert_eq!(rec.produced_instance_page_id, None);
        assert_eq!(rec.produced_version, None);
    }

    #[test]
    fn dead_letter_is_terminal_and_records_reason() {
        // A dead-lettered run is idempotency-terminal (re-delivery dropped) and
        // exposes its loop-control reason.
        let ledger = Ledger::open_in_memory().expect("open");
        let id = match ledger.begin_run(&trigger("DL")).expect("begin DL") {
            LedgerDecision::Created(id) => id,
            other => panic!("expected Created, got {other:?}"),
        };
        ledger
            .dead_letter(&id, DeadLetterReason::Cycle)
            .expect("dead-letter DL");
        let rec = ledger.get_run("acme", "DL").expect("get").expect("present");
        assert_eq!(rec.status, RunStatus::DeadLetter);
        assert_eq!(rec.reason.as_deref(), Some("cycle"));
        assert_eq!(
            ledger.begin_run(&trigger("DL")).expect("re-begin DL"),
            LedgerDecision::AlreadyTerminal,
            "a dead-lettered run is terminal — a re-delivery must drop"
        );
    }

    #[test]
    fn failed_run_is_retriable_not_wedged() {
        // #157 reconciles the #149 failed-terminal edge: a transient `failed`
        // run must be re-claimable (Created with a fresh run id), NOT reported
        // AlreadyTerminal — otherwise an operator re-drive / poller backstop
        // could never re-attempt it.
        let ledger = Ledger::open_in_memory().expect("open");
        let first = match ledger.begin_run(&trigger("FR")).expect("begin FR") {
            LedgerDecision::Created(id) => id,
            other => panic!("expected Created, got {other:?}"),
        };
        ledger
            .complete(&first, RunStatus::Failed, None)
            .expect("fail FR");
        let second = ledger.begin_run(&trigger("FR")).expect("re-begin FR");
        match second {
            LedgerDecision::Created(id) => assert_ne!(
                id.as_str(),
                first.as_str(),
                "a re-claimed failed run mints a fresh run id"
            ),
            other => panic!("a failed run must be re-claimable (Created), got {other:?}"),
        }
        // Still exactly one row for the event (re-claim updates in place).
        assert_eq!(ledger.count_runs("acme").expect("count"), 1);
    }

    #[test]
    fn dlq_list_and_requeue_round_trip() {
        // A dead-lettered run is listed in the DLQ; requeueing it clears the
        // terminal block so a re-delivery Creates again (re-driveable).
        let ledger = Ledger::open_in_memory().expect("open");
        let id = match ledger.begin_run(&trigger("DLQ1")).expect("begin") {
            LedgerDecision::Created(id) => id,
            other => panic!("expected Created, got {other:?}"),
        };
        ledger
            .dead_letter(&id, DeadLetterReason::RetriesExhausted)
            .expect("dead-letter");

        let listed = ledger.list_dead_letters().expect("list dlq");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].event_id, "DLQ1");
        assert_eq!(listed[0].reason.as_deref(), Some("retries_exhausted"));

        // Re-delivery of a dead-lettered event drops (terminal) until requeued.
        assert_eq!(
            ledger.begin_run(&trigger("DLQ1")).expect("re-begin"),
            LedgerDecision::AlreadyTerminal,
        );

        let (tenant, event_id) = ledger.requeue_dead_letter(id.as_str()).expect("requeue");
        assert_eq!((tenant.as_str(), event_id.as_str()), ("acme", "DLQ1"));
        assert!(ledger.list_dead_letters().expect("list").is_empty());
        // Requeue resets the row to `pending` (re-driveable) with a fresh run
        // id; the operator path re-enqueues a trigger directly, so a later
        // begin sees it in-flight (no longer the terminal AlreadyTerminal that
        // wedged it). It is back on the runnable path.
        let rec = ledger
            .get_run("acme", "DLQ1")
            .expect("get")
            .expect("present");
        assert_eq!(rec.status, RunStatus::Pending);
        assert_eq!(rec.reason, None, "requeue clears the dead-letter reason");
        assert_ne!(rec.run_id, id.0, "requeue mints a fresh run id");
        assert_eq!(
            ledger
                .begin_run(&trigger("DLQ1"))
                .expect("re-begin post-requeue"),
            LedgerDecision::InFlight,
            "a requeued (pending) row is in-flight, no longer terminal"
        );
    }

    #[test]
    fn requeue_by_event_only_targets_dead_letters() {
        let ledger = Ledger::open_in_memory().expect("open");
        let id = match ledger.begin_run(&trigger("DLQ2")).expect("begin") {
            LedgerDecision::Created(id) => id,
            other => panic!("expected Created, got {other:?}"),
        };
        // A pending (not dead-lettered) run is not requeueable.
        assert!(ledger.requeue_dead_letter_by_event("acme", "DLQ2").is_err());
        ledger
            .dead_letter(&id, DeadLetterReason::BadOutput)
            .expect("dead-letter");
        let fresh = ledger
            .requeue_dead_letter_by_event("acme", "DLQ2")
            .expect("requeue by event");
        assert_ne!(fresh, id.0, "requeue mints a fresh run id");
        let rec = ledger
            .get_run("acme", "DLQ2")
            .expect("get")
            .expect("present");
        assert_eq!(rec.status, RunStatus::Pending);
    }

    #[test]
    fn list_pending_finds_in_flight_rows() {
        let ledger = Ledger::open_in_memory().expect("open");
        let _ = ledger.begin_run(&trigger("P1")).expect("begin P1");
        let p2 = match ledger.begin_run(&trigger("P2")).expect("begin P2") {
            LedgerDecision::Created(id) => id,
            other => panic!("expected Created, got {other:?}"),
        };
        ledger
            .complete(&p2, RunStatus::Processed, None)
            .expect("complete P2");
        let pending = ledger.list_pending().expect("list pending");
        assert_eq!(pending.len(), 1, "only the in-flight row is pending");
        assert_eq!(pending[0].event_id, "P1");
    }

    #[test]
    fn count_runs_for_root_counts_the_cascade_tree() {
        let ledger = Ledger::open_in_memory().expect("open");
        // Two hops sharing a root, plus an unrelated root.
        let mut hop0 = trigger("R0");
        hop0.lineage = Lineage::root("R0");
        let mut hop1 = trigger("R0-HOP1");
        hop1.lineage = Lineage {
            root_event_id: "R0".into(),
            depth: 1,
            lineage_path: vec!["R0".into(), "R0-HOP1".into()],
            instance_path: vec![],
            trace_id: None,
            parent_run_id: None,
        };
        let other = trigger("R9");
        let _ = ledger.begin_run(&hop0).expect("hop0");
        let _ = ledger.begin_run(&hop1).expect("hop1");
        let _ = ledger.begin_run(&other).expect("other");
        assert_eq!(
            ledger.count_runs_for_root("acme", "R0").expect("count"),
            2,
            "both hops sharing root R0 are counted"
        );
    }

    #[test]
    fn get_run_round_trips_fields() {
        let ledger = Ledger::open_in_memory().expect("open");
        let mut t = trigger("C");
        t.instance_page_id = Some("inst-9".to_owned());
        let _ = ledger.begin_run(&t).expect("begin C");
        let rec = ledger.get_run("acme", "C").expect("get").expect("present");
        assert_eq!(rec.event_id, "C");
        assert_eq!(rec.instance_page_id, Some("inst-9".to_owned()));
        assert_eq!(rec.status, RunStatus::Pending);
        assert_eq!(rec.root_event_id, "C");
    }

    #[test]
    fn count_all_statuses_returns_all_buckets_in_one_query() {
        let ledger = Ledger::open_in_memory().expect("open");
        let mk = |id: &str| match ledger.begin_run(&trigger(id)).expect("begin") {
            LedgerDecision::Created(r) => r,
            other => panic!("expected Created, got {other:?}"),
        };
        let _pending = mk("S-PEND");
        let proc1 = mk("S-PROC-1");
        let proc2 = mk("S-PROC-2");
        let fail = mk("S-FAIL");
        let dlq = mk("S-DLQ");
        let canc = mk("S-CANC");
        let plan = mk("S-PLAN");
        ledger.complete(&proc1, RunStatus::Processed, None).unwrap();
        ledger.complete(&proc2, RunStatus::Processed, None).unwrap();
        ledger.mark(&fail, RunStatus::Failed).unwrap();
        ledger
            .dead_letter(&dlq, DeadLetterReason::Permanent)
            .unwrap();
        ledger.complete(&canc, RunStatus::Cancelled, None).unwrap();
        ledger.complete(&plan, RunStatus::Planned, None).unwrap();

        let before = ledger.status_query_count();
        let counts = ledger.count_all_statuses().expect("count_all_statuses");
        let queries_used = ledger.status_query_count() - before;

        assert_eq!(
            queries_used, 1,
            "count_all_statuses must use a single GROUP BY query"
        );
        assert_eq!(
            counts,
            RunStatusCounts {
                pending: 1,
                processed: 2,
                failed: 1,
                dead_letter: 1,
                cancelled: 1,
                planned: 1,
                total: 7,
            }
        );
    }
}
