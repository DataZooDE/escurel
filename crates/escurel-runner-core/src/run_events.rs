//! A run's lifecycle as `escurel:run` system events (knowledge-workbench
//! backend P1, BRD FR-R-1/2/4/5).
//!
//! The ledger stays the source of truth for admission and retry; these
//! events are its PROJECTION for the humans watching a run — `run-started`
//! when a harness is about to run, one `run-attempt` per try, and
//! `run-finished` with the ledger's terminal. They are `kind: system`
//! (bookkeeping, never inbox work: the gateway stores them `processed` on
//! the target page and the runner's own gate never dispatches them), and
//! they are **best-effort**: a gateway that refuses them must not fail a
//! run that made progress, so every writer returns the client error for
//! the caller to log and count, never to act on.
//!
//! A human steering the run (#820) adds one `run-inject` per message.
//!
//! Event ids are deterministic (`run:<run_id>:started`, `:attempt:<n>`,
//! `:inject:<n>`, `:finished`), so re-emission — a retry, recovery after a crash — is
//! idempotent through `capture_event`'s first-writer-wins.

use escurel_client::{CaptureEventRequest, Client, Error, ListEventsRequest};
use escurel_types::run_record::{RunFinishedBody, RunUsage, RunnerProvenance, TranscriptSummary};
use serde_json::{Value, json};

/// The label every run lifecycle event carries.
pub const RUN_EVENT_LABEL: &str = "escurel:run";

/// What every run event says about its run (`provenance.runner`).
#[derive(Debug, Clone)]
pub struct RunEventCtx {
    /// Stable identity of the existing private ledger retaining this run policy.
    pub runner_ledger_id: Option<String>,
    /// Runner id (`ESCUREL_RUNNER_ID`) executing this run.
    pub runner_id: Option<String>,
    pub skill_revision: Option<crate::SkillRevision>,
    pub predecessor_run_id: Option<String>,
    pub run_id: String,
    pub root_event_id: String,
    /// The event this run was triggered by.
    pub trigger_event_id: String,
    /// The triggering event's label — the skill the run works for, which
    /// `usage_report` groups by. `None` when unknown (crash recovery).
    pub skill: Option<String>,
    /// The agent profile the run executes as (#823), when it has one —
    /// what `usage_report`'s `agent` grouping reads.
    pub agent: Option<String>,
    /// The run that emitted the trigger, for a cascade hop.
    pub parent_run_id: Option<String>,
    pub depth: u32,
    pub lineage_path: Vec<String>,
    /// The instances the cascade wrote so far (the trigger's `instance_path`). Recorded on `run-started` so
    /// the gateway can give a capture the run's agent makes the run's lineage, not what the agent wrote.
    pub instance_path: Vec<String>,
    pub trace_id: Option<String>,
    pub harness: String,
    pub model: Option<String>,
    pub thinking: Option<escurel_types::runtime::ThinkingLevel>,
    pub max_attempts: u32,
    /// The page the run is folding into — where the events attach. `None`
    /// for an unassigned trigger; the events then stay unassigned too.
    pub target_page_id: Option<String>,
    /// The manual start's block (workbench backend P2-5), when the run was
    /// asked for by hand: `{mode, harness?, requested_by, …}`.
    pub manual: Option<Value>,
}

/// The ledger terminal a `run-finished` reports.
#[derive(Debug, Clone)]
pub enum RunFinish {
    /// Landed (`produced` = the confirmed page + version) or converged with
    /// nothing to do (`produced: None`). `held` = the effect is a draft.
    Processed {
        produced: Option<(String, String)>,
        held: bool,
    },
    /// Retriable by an operator re-drive. `reason` is the slug
    /// (`permanent`); `error` is the last attempt's own message, when there
    /// is one — what a human reads to know what to change.
    Failed {
        reason: String,
        error: Option<String>,
    },
    /// Terminal for the loop controls, the retry policy or a permanent
    /// failure; `error` is the last attempt's own message, when there is one.
    DeadLetter {
        reason: String,
        error: Option<String>,
    },
    /// Stopped on request while live (workbench backend P2-3a); `reason` is
    /// the requester's, when they gave one.
    Cancelled { reason: String },
    /// A plan-mode run reported its plan and stopped (P2-5b); the plan
    /// rides in the body like every terminal's.
    Planned,
}

/// What one attempt reported.
#[derive(Debug, Clone)]
pub struct AttemptReport {
    pub attempt: u32,
    pub started_at: String,
    pub ended_at: String,
    /// `ok` | `converged` | `failed` | `timeout`.
    pub outcome: &'static str,
    pub error: Option<String>,
}

/// Now, in the space-separated microsecond form DuckDB's `TRY_CAST` reads
/// back exactly (the same one the workflow status writer uses).
#[must_use]
pub fn now_ts() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%d %H:%M:%S%.6f")
        .to_string()
}

impl RunEventCtx {
    fn provenance(&self, extra: Value) -> Value {
        let mut rest = serde_json::Map::new();
        if let Some(id) = &self.runner_ledger_id {
            rest.insert("runner_ledger_id".into(), json!(id));
        }
        if let Some(revision) = &self.skill_revision {
            rest.insert("skill_revision".to_owned(), json!(revision));
        }
        if let Some(predecessor) = &self.predecessor_run_id {
            rest.insert("predecessor_run_id".to_owned(), json!(predecessor));
        }
        rest.insert("event_id".to_owned(), json!(self.trigger_event_id));
        rest.insert("depth".to_owned(), json!(self.depth));
        rest.insert("lineage_path".to_owned(), json!(self.lineage_path));
        rest.insert("instance_path".to_owned(), json!(self.instance_path));
        rest.insert("harness".to_owned(), json!(self.harness));
        rest.insert("max_attempts".to_owned(), json!(self.max_attempts));
        if let Some(t) = &self.trace_id {
            rest.insert("trace_id".to_owned(), json!(t));
        }
        if let Some(m) = &self.manual {
            rest.insert("manual".to_owned(), m.clone());
        }
        let runner = RunnerProvenance {
            run_id: Some(self.run_id.clone()),
            runner_id: self.runner_id.clone(),
            root_event_id: Some(self.root_event_id.clone()),
            skill: self.skill.clone(),
            agent: self.agent.clone(),
            model: self.model.clone(),
            thinking: self.thinking,
            target_page_id: self.target_page_id.clone(),
            parent_run_id: self.parent_run_id.clone(),
            rest,
        };
        let mut runner = serde_json::to_value(runner).unwrap_or_else(|_| json!({}));
        if let Some(obj) = extra.as_object() {
            for (k, v) in obj {
                runner[k] = v.clone();
            }
        }
        json!({ "runner": runner })
    }

    async fn write(
        &self,
        client: &Client,
        suffix: &str,
        title: &str,
        body: Value,
        extra: Value,
    ) -> Result<(), Error> {
        client
            .capture_event(CaptureEventRequest {
                event_id: format!("run:{}:{suffix}", self.run_id),
                at: now_ts(),
                source: "escurel-runner".to_owned(),
                mime: "application/json".to_owned(),
                label_skill: RUN_EVENT_LABEL.to_owned(),
                instance_page_id: self.target_page_id.clone().unwrap_or_default(),
                title: title.to_owned(),
                body: body.to_string(),
                provenance: self.provenance(extra),
                kind: "system".to_owned(),
            })
            .await
            .map(|_| ())
    }

    /// `run-started`: the ledger admitted the run and a harness is about to
    /// run it.
    ///
    /// # Errors
    /// The gateway's refusal, for the caller to log — never to act on.
    pub async fn emit_started(&self, client: &Client) -> Result<(), Error> {
        self.write(
            client,
            "started",
            "run-started",
            json!({}),
            json!({ "attempt": 0 }),
        )
        .await
    }

    /// One `run-attempt` per try, written when the try ends.
    ///
    /// # Errors
    /// As [`Self::emit_started`].
    pub async fn emit_attempt(&self, client: &Client, report: &AttemptReport) -> Result<(), Error> {
        let mut body = json!({
            "attempt": report.attempt,
            "started_at": report.started_at,
            "ended_at": report.ended_at,
            "outcome": report.outcome,
        });
        if let Some(e) = &report.error {
            body["error"] = json!(e);
        }
        self.write(
            client,
            &format!("attempt:{}", report.attempt),
            "run-attempt",
            body,
            json!({ "attempt": report.attempt }),
        )
        .await
    }

    /// `run-inject`: the `n`th message a human (`requested_by`) sent the live
    /// session. The text is recorded whole — it is the requester's own
    /// message, and auditing who steered a run with what is the point.
    ///
    /// # Errors
    /// As [`Self::emit_started`].
    pub async fn emit_inject(
        &self,
        client: &Client,
        n: u32,
        text: &str,
        requested_by: &str,
    ) -> Result<(), Error> {
        self.write(
            client,
            &format!("inject:{n}"),
            "run-inject",
            json!({ "n": n, "text": text, "bytes": text.len(), "requested_by": requested_by }),
            json!({ "injected_by": requested_by }),
        )
        .await
    }

    /// `run-finished` with the ledger's terminal, the harness's last summary
    /// and tool-call count, the stored transcript, and the run's final plan (the newest
    /// `run-progress` snapshot the agent reported, read back best-effort).
    ///
    /// # Errors
    /// As [`Self::emit_started`].
    #[allow(clippy::too_many_arguments)]
    pub async fn emit_finished(
        &self,
        client: &Client,
        attempts: u32,
        finish: &RunFinish,
        summary: &str,
        tool_calls: u32,
        autonomy: Option<&str>,
        usage: Option<RunUsage>,
        transcript: Option<TranscriptSummary>,
    ) -> Result<(), Error> {
        let (status, produced, held, reason) = match finish {
            RunFinish::Processed { produced, held } => ("processed", produced.clone(), *held, None),
            RunFinish::Failed { reason, .. } => ("failed", None, false, Some(reason.clone())),
            RunFinish::DeadLetter { reason, .. } => {
                ("dead_letter", None, false, Some(reason.clone()))
            }
            RunFinish::Cancelled { reason } => ("cancelled", None, false, Some(reason.clone())),
            RunFinish::Planned => ("planned", None, false, None),
        };
        let plan = self.latest_plan(client).await;
        let error = match finish {
            RunFinish::Failed { error, .. } | RunFinish::DeadLetter { error, .. } => error.clone(),
            _ => None,
        };
        let body = RunFinishedBody {
            status: status.to_owned(),
            attempts,
            held,
            summary: summary.to_owned(),
            tool_calls,
            produced_instance: produced.as_ref().map(|(p, _)| p.clone()),
            produced_version: produced.as_ref().map(|(_, v)| v.clone()),
            plan,
            usage,
            transcript,
            reason,
            error,
        };
        let body = serde_json::to_value(body).unwrap_or_else(|_| json!({}));
        let mut extra = json!({ "attempt": attempts });
        if let Some(a) = autonomy {
            extra["autonomy"] = json!(a);
        }
        self.write(client, "finished", "run-finished", body, extra)
            .await
    }

    /// The newest `run-progress` snapshot's plan, or `null`.
    async fn latest_plan(&self, client: &Client) -> Value {
        let Ok(page) = client
            .list_events(ListEventsRequest {
                run_id: self.run_id.clone(),
                include_system: true,
                ..Default::default()
            })
            .await
        else {
            return Value::Null;
        };
        page.events
            .iter()
            .filter(|e| e.title == "run-progress")
            .next_back()
            .and_then(|e| serde_json::from_str::<Value>(&e.body).ok())
            .map(|b| b["plan"].clone())
            .unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_types::runtime::ThinkingLevel;

    #[test]
    fn run_event_provenance_records_runner_id_and_thinking() {
        let ctx = RunEventCtx {
            runner_ledger_id: None,
            runner_id: Some("macbook-air".into()),
            skill_revision: None,
            predecessor_run_id: None,
            run_id: "run-1".into(),
            root_event_id: "ev-1".into(),
            trigger_event_id: "ev-1".into(),
            skill: Some("note".into()),
            agent: None,
            parent_run_id: None,
            depth: 0,
            lineage_path: vec!["ev-1".into()],
            instance_path: vec![],
            trace_id: None,
            harness: "claude".into(),
            model: Some("opus".into()),
            thinking: Some(ThinkingLevel::High),
            max_attempts: 3,
            target_page_id: None,
            manual: None,
        };
        let prov = ctx.provenance(json!({ "attempt": 1 }));
        assert_eq!(prov["runner"]["runner_id"], "macbook-air");
        assert_eq!(prov["runner"]["model"], "opus");
        assert_eq!(prov["runner"]["thinking"], "high");
        let parsed = RunnerProvenance::of(&prov);
        assert_eq!(parsed.runner_id.as_deref(), Some("macbook-air"));
        assert_eq!(parsed.thinking, Some(ThinkingLevel::High));
    }
}
