//! A harness that refuses to run, for a workflow-declared harness this runner
//! cannot build.
//!
//! `resolve_harness` returns this INSTEAD of silently falling back to the
//! runner's default harness. Falling back would run a DIFFERENT harness (e.g.
//! `echo`) against a real workflow step — writing a fabricated, deterministic
//! stand-in result into the tenant's knowledge base and marking real events
//! processed. A step whose declared harness is unavailable must **fail closed**:
//! the refusal maps to [`HarnessError::Unsupported`] → a PERMANENT reconcile
//! failure, so the step dead-letters with a reason naming the harness the
//! deployment lacks. The operator fixes the selector (or deploys a runner that
//! provides it), never the retry budget — the same posture the `gemini` arm
//! takes when its key is missing.

use async_trait::async_trait;
use escurel_runner_core::TaskContext;

use crate::harness::{Harness, HarnessError, HarnessOutcome};

/// See the module docs. Holds the declared name only for the diagnostic.
pub struct RefusingHarness {
    declared: String,
    /// Why, when it is not "cannot build".
    reason: Option<String>,
}

impl RefusingHarness {
    /// A refusing harness for a workflow that declared `declared`, which this
    /// runner cannot build.
    pub fn new(declared: impl Into<String>) -> Self {
        Self {
            declared: declared.into(),
            reason: None,
        }
    }

    /// A refusing harness for a manual start that asked for `declared`,
    /// which this runner could build but is not allowed to run
    /// (`ESCUREL_RUNNER_HARNESS_ALLOW`; workbench backend P2-5).
    pub fn not_allowed(declared: impl Into<String>) -> Self {
        let declared = declared.into();
        Self {
            reason: Some(format!(
                "the manual start asks for harness `{declared}`, which is not in this \
                 runner's ESCUREL_RUNNER_HARNESS_ALLOW; refusing rather than running the \
                 default harness in its place"
            )),
            declared,
        }
    }

    /// A refusing harness for a skill whose `model:` names `model`, which
    /// is not in this runner's `ESCUREL_RUNNER_MODEL_ALLOW` — running the
    /// runner's own model in its place would quietly change what the skill
    /// asked for.
    pub fn model_not_allowed(model: impl Into<String>) -> Self {
        let model = model.into();
        Self {
            reason: Some(format!(
                "the skill asks for model `{model}`, which is not in this runner's \
                 ESCUREL_RUNNER_MODEL_ALLOW; refusing rather than running the runner's \
                 own model in its place"
            )),
            declared: model,
        }
    }

    /// A refusing harness for a run whose agent profile (#823) cannot be used —
    /// `reason` names the agent and why.
    pub fn agent_refused(reason: impl Into<String>) -> Self {
        Self {
            reason: Some(reason.into()),
            declared: "agent".to_owned(),
        }
    }

    /// A refusing harness for `harness`, which this runner knows but could not
    /// build for this run (`reason` says why — a key file gone, say).
    pub fn unbuildable(harness: &str, reason: impl Into<String>) -> Self {
        Self {
            reason: Some(format!(
                "harness `{harness}` could not be built for this run: {}",
                reason.into()
            )),
            declared: harness.to_owned(),
        }
    }

    /// A refusing harness for a skill whose `model:` names `model` while
    /// the resolved harness `harness` takes no per-run model.
    pub fn model_unsupported(harness: &str, model: impl Into<String>) -> Self {
        let model = model.into();
        Self {
            reason: Some(format!(
                "the skill asks for model `{model}`, but harness `{harness}` cannot run a \
                 per-skill model; refusing rather than running its own model in its place"
            )),
            declared: model,
        }
    }

    /// A refusing harness for an explicit `thinking` override (`manual`, `agent`,
    /// or `skill`) while the resolved `harness` does not support thinking levels.
    pub fn thinking_unsupported(
        harness: &str,
        level: escurel_types::runtime::ThinkingLevel,
    ) -> Self {
        Self {
            reason: Some(format!(
                "the run asks for thinking level `{level}`, but harness `{harness}` does not \
                 support thinking levels; refusing rather than silently ignoring the override"
            )),
            declared: format!("{harness}:{level}"),
        }
    }
}

#[async_trait]
impl Harness for RefusingHarness {
    fn name(&self) -> &str {
        "refusing"
    }

    async fn run(&self, _task: &TaskContext) -> Result<HarnessOutcome, HarnessError> {
        if let Some(reason) = &self.reason {
            return Err(HarnessError::Unsupported {
                harness: "refusing",
                reason: reason.clone(),
            });
        }
        Err(HarnessError::Unsupported {
            harness: "refusing",
            reason: format!(
                "the workflow declares harness `{declared}`, which this runner cannot build; \
                 refusing rather than falling back to the default harness, which would write a \
                 fabricated stand-in result into a real corpus. Deploy a runner that provides \
                 `{declared}`, or fix the plan's `harness:` declaration.",
                declared = self.declared
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_types::runtime::ThinkingLevel;

    #[tokio::test]
    async fn thinking_unsupported_fails_closed_naming_harness_and_level() {
        let h = RefusingHarness::thinking_unsupported("echo", ThinkingLevel::High);
        let task = TaskContext::for_test(
            "inst".into(),
            "in".into(),
            "http://127.0.0.1:1/mcp".into(),
            vec![],
            escurel_runner_core::SecretString::from("tok".to_owned()),
        );
        let err = h.run(&task).await.expect_err("must fail closed");
        let msg = err.to_string();
        assert!(matches!(err, HarnessError::Unsupported { .. }), "{err:?}");
        assert!(msg.contains("echo") && msg.contains("high"), "{msg}");
    }
}
